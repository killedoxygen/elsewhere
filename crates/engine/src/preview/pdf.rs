//! One isolated PDFium instance per open document. Only the current page
//! needs a bitmap. A cancelled call must discard its instance.
mod sandbox;
mod source;

use super::Content;
use crate::transfer::{Node, Pool};
use anyhow::{Context, Result, bail, ensure};
use sandbox::Host;
use source::Source;
use std::time::Duration;
use tokio::time::timeout;
use wasmtime::{Instance, Memory, Store, WasmParams, WasmResults};

const FUEL: u64 = 10_000_000_000;
const DEADLINE: Duration = Duration::from_secs(30);

pub struct Document {
    store: Store<Host>,
    instance: Instance,
    memory: Memory,
    access: u32,
    handle: u32,
    pages: u32,
    unlocked: bool,
    interrupted: bool,
}

impl Document {
    pub(super) async fn open(file: Node, pool: Pool, size: u64) -> Result<Content> {
        ensure!(
            (8..=u32::MAX as u64).contains(&size),
            "Invalid PDF size or PDF larger than 4 GiB."
        );
        timeout(DEADLINE, Self::load(file, pool, size))
            .await
            .context("Opening the PDF took too long.")?
    }

    async fn load(file: Node, pool: Pool, size: u64) -> Result<Content> {
        let mut source = Source::open(file, pool, size).await?;
        let mut header = [0; 1024];
        source
            .read(0, &mut header[..size.min(1024) as usize])
            .await?;
        ensure!(
            header.windows(5).any(|s| s == b"%PDF-"),
            "Missing PDF header."
        );
        Self::initialize(source).await
    }

    async fn initialize(source: Source) -> Result<Content> {
        let size = source.size;
        let (mut store, instance, callback) = sandbox::instantiate(source).await?;
        let memory = instance
            .get_memory(&mut store, "memory")
            .context("Missing PDF memory")?;
        let mut pdf = Box::new(Self {
            store,
            instance,
            memory,
            access: 0,
            handle: 0,
            pages: 0,
            unlocked: false,
            interrupted: false,
        });
        pdf.call::<_, ()>("__wasm_call_ctors", ()).await?;
        pdf.call::<_, ()>("FPDF_InitLibrary", ()).await?;
        // FPDF_FILEACCESS in wasm32: byte length, GetBlock callback, context.
        let ptr = pdf.call::<_, u32>("malloc", 12).await?;
        ensure!(ptr != 0, "PDF allocation failed.");
        for (i, value) in [size as u32, callback, 0].into_iter().enumerate() {
            memory.write(&mut pdf.store, ptr as usize + 4 * i, &value.to_le_bytes())?;
        }
        pdf.access = ptr;
        pdf.finish_open(0, 0).await
    }

    pub async fn unlock(
        mut self: Box<Self>,
        password: zeroize::Zeroizing<String>,
    ) -> Result<Content> {
        ensure!(self.handle == 0, "PDF already open.");
        ensure!(
            password.len() <= 1024 && !password.contains('\0'),
            "Invalid PDF password."
        );
        self.store.set_fuel(FUEL)?;
        self.store.data_mut().source.fetched = 0;
        let len = password.len() + 1;
        let ptr = self.call::<_, u32>("malloc", len as u32).await?;
        ensure!(ptr != 0, "PDF allocation failed.");
        self.memory
            .write(&mut self.store, ptr as usize, password.as_bytes())?;
        self.memory
            .write(&mut self.store, ptr as usize + len - 1, &[0])?;
        drop(password);
        timeout(DEADLINE, self.finish_open(ptr, len))
            .await
            .context("Unlocking the PDF took too long.")?
    }

    async fn finish_open(mut self: Box<Self>, password: u32, len: usize) -> Result<Content> {
        self.handle = self
            .call("FPDF_LoadCustomDocument", (self.access, password))
            .await?;
        if password != 0 {
            self.memory
                .write(&mut self.store, password as usize, &[0; 1025][..len])?;
            self.call::<_, ()>("free", password).await?;
        }
        if self.handle == 0 {
            match self.call::<_, i32>("FPDF_GetLastError", ()).await? {
                4 => return Ok(Content::LockedPdf(self, password != 0)),
                _ => bail!("This PDF is damaged or unsupported."),
            }
        }
        let count = self
            .call::<_, i32>("FPDF_GetPageCount", self.handle)
            .await?;
        ensure!(count > 0, "This PDF has no readable pages.");
        self.pages = count as u32;
        self.unlocked = password != 0;
        Ok(Content::Pdf(self))
    }

    /// The password is never retained for a second instance.
    pub fn can_restart(&self) -> bool {
        !self.unlocked
    }

    /// A page-level error leaves PDFium usable. A trap or a cancelled
    /// guest call leaves it partway through an operation.
    pub fn interrupted(&self) -> bool {
        self.interrupted
    }

    /// Discard interrupted guest state while keeping the open handle and
    /// byte cache. Never resolve a potentially changed path a second time.
    pub async fn restart(self: Box<Self>) -> Result<Box<Self>> {
        ensure!(self.can_restart(), "Reopen the PDF to enter its password.");
        let mut source = self.store.into_data().source;
        source.fetched = 0;
        match timeout(DEADLINE, Self::initialize(source)).await?? {
            Content::Pdf(pdf) if pdf.pages == self.pages => Ok(pdf),
            _ => bail!("The PDF changed. Reopen the preview."),
        }
    }

    async fn call<A: WasmParams + Sync, R: WasmResults + Sync>(
        &mut self,
        name: &str,
        args: A,
    ) -> Result<R> {
        let f = self
            .instance
            .get_typed_func::<A, R>(&mut self.store, name)?;
        ensure!(!self.interrupted, "Interrupted PDF renderer.");
        self.interrupted = true;
        let value = f.call_async(&mut self.store, args).await?;
        self.interrupted = false;
        Ok(value)
    }

    pub fn pages(&self) -> u32 {
        self.pages
    }

    /// The frame is already in the BGRA byte order used by GPUI.
    pub async fn render(&mut self, page: u32) -> Result<image::Frame> {
        ensure!(page < self.pages, "Page outside this PDF.");
        self.store.set_fuel(FUEL)?;
        self.store.data_mut().source.fetched = 0;
        timeout(DEADLINE, self.rasterize(page))
            .await
            .context("Rendering the PDF page took too long.")?
    }

    async fn rasterize(&mut self, index: u32) -> Result<image::Frame> {
        let page = self
            .call::<_, u32>("FPDF_LoadPage", (self.handle, index))
            .await?;
        ensure!(page != 0, "Couldn’t load page {}.", index + 1);
        let result = self.draw(page).await;
        if !self.interrupted {
            self.call::<_, ()>("FPDF_ClosePage", page).await?;
        }
        result
    }

    async fn draw(&mut self, page: u32) -> Result<image::Frame> {
        let width = self.call::<_, f32>("FPDF_GetPageWidthF", page).await?;
        let height = self.call::<_, f32>("FPDF_GetPageHeightF", page).await?;
        ensure!(
            width.is_finite() && height.is_finite() && width > 0. && height > 0.,
            "Invalid PDF page size."
        );
        // Normalize before scaling even for extreme media boxes. Bound
        // both sides so a page can never allocate more than 9 MiB of pixels.
        let pixels = |n: f32| (n / width.max(height) * 1536.).round().max(1.) as u32;
        let (w, h) = (pixels(width), pixels(height));
        let bitmap = self.call::<_, u32>("FPDFBitmap_Create", (w, h, 1)).await?;
        ensure!(bitmap != 0, "PDF bitmap allocation failed.");
        let result = self.paint(page, bitmap, w, h).await;
        if !self.interrupted {
            self.call::<_, ()>("FPDFBitmap_Destroy", bitmap).await?;
        }
        result
    }

    async fn paint(&mut self, page: u32, bitmap: u32, w: u32, h: u32) -> Result<image::Frame> {
        let ok = self
            .call::<_, i32>("FPDFBitmap_FillRect", (bitmap, 0, 0, w, h, -1))
            .await?;
        ensure!(ok != 0, "Couldn’t initialize the PDF page.");
        // Render static annotations. Never initialize forms or execute actions.
        self.call::<_, ()>("FPDF_RenderPageBitmap", (bitmap, page, 0, 0, w, h, 0, 1))
            .await?;
        let ptr = self.call::<_, u32>("FPDFBitmap_GetBuffer", bitmap).await?;
        let mut pixels = image::RgbaImage::new(w, h);
        self.memory.read(&self.store, ptr as usize, &mut pixels)?;
        Ok(image::Frame::new(pixels))
    }
}

#[cfg(test)]
pub(crate) mod tests;

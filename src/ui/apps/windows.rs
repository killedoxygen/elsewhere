use super::{Artwork, Icons, Opener};
use anyhow::Result;
use std::{ffi::OsStr, os::windows::ffi::OsStrExt, path::Path};
use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, SIZE},
        Graphics::Gdi::*,
        System::Com::*,
        UI::Shell::*,
    },
    core::{HRESULT, HSTRING, PCWSTR, PWSTR},
};

fn query(extension: &HSTRING, field: ASSOCSTR) -> Option<String> {
    let mut buffer = [0; 1024];
    let mut len = buffer.len() as u32;
    // SAFETY: len counts UTF-16 units including the terminator. S_FALSE means
    // the buffer was too small and contains no usable value.
    let hr = unsafe {
        AssocQueryStringW(
            ASSOCF_INIT_IGNOREUNKNOWN,
            field,
            extension,
            PCWSTR::null(),
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut len,
        )
    };
    (hr.0 == 0 && len > 1).then(|| String::from_utf16_lossy(&buffer[..len as usize - 1]))
}

pub(super) fn default_app(path: &Path, icons: &Icons) -> Option<Opener> {
    let ext = format!(".{}", path.extension()?.to_str()?);
    let extension = HSTRING::from(&ext);
    let name = query(&extension, ASSOCSTR_FRIENDLYAPPNAME)?;
    let icon = icons.get(&ext, || {
        // Packaged applications may share a generic executable. Prefer the
        // actual AppsFolder item, then the associated desktop executable.
        let id = query(&extension, ASSOCSTR_APPID).map(|id| format!(r"shell:AppsFolder\{id}"));
        let app = id.as_deref().and_then(artwork);
        app.or_else(|| artwork(&query(&extension, ASSOCSTR_EXECUTABLE)?))
    });
    Some(Opener {
        name: name.into(),
        icon,
    })
}

fn artwork(item: &str) -> Option<Artwork> {
    // SAFETY: use COM objects only on this thread. A pool worker may already
    // have a different apartment, in which case leave that apartment alone.
    unsafe {
        let init = CoInitializeEx(None, COINIT_MULTITHREADED);
        let result = (|| {
            let item: IShellItemImageFactory =
                SHCreateItemFromParsingName(&HSTRING::from(item), None).ok()?;
            let bitmap = item
                .GetImage(SIZE { cx: 48, cy: 48 }, SIIGBF_ICONONLY | SIIGBF_SCALEUP)
                .ok()?;
            let frame = read_icon(bitmap);
            let _ = DeleteObject(bitmap.into());
            frame
        })();
        if init.is_ok() {
            CoUninitialize();
        }
        result
    }
}

fn read_icon(bitmap: HBITMAP) -> Option<Artwork> {
    let mut header = BITMAPINFO::default();
    header.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    // SAFETY: first query the actual dimensions, then request exactly that
    // many rows of tightly packed, top-down BGRA into the sized allocation.
    let bytes = unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.is_invalid() {
            return None;
        }
        let pixels = (|| {
            if GetDIBits(dc, bitmap, 0, 0, None, &mut header, DIB_RGB_COLORS) == 0 {
                return None;
            }
            let (w, h) = (
                header.bmiHeader.biWidth,
                header.bmiHeader.biHeight.unsigned_abs(),
            );
            if !(1..=256).contains(&w) || !(1..=256).contains(&h) {
                return None;
            }
            header.bmiHeader.biHeight = -(h as i32);
            header.bmiHeader.biBitCount = 32;
            header.bmiHeader.biCompression = BI_RGB.0;
            let mut pixels = image::RgbaImage::new(w as u32, h);
            (GetDIBits(
                dc,
                bitmap,
                0,
                h,
                Some(pixels.as_mut_ptr().cast()),
                &mut header,
                DIB_RGB_COLORS,
            ) == h as i32)
                .then_some(pixels)
        })();
        let _ = DeleteDC(dc);
        pixels?
    };
    Some(std::sync::Arc::new(gpui::RenderImage::new([
        image::Frame::new(bytes),
    ])))
}

pub(super) fn choose(path: &Path) -> Result<()> {
    let file: Vec<_> = OsStr::new(path).encode_wide().chain([0]).collect();
    let info = OPENASINFO {
        pcszFile: PCWSTR(file.as_ptr()),
        oaifInFlags: OAIF_EXEC,
        ..Default::default()
    };
    // SAFETY: open_using runs on a dedicated thread. Keep the path alive until
    // the modal shell dialog closes and balance every successful COM init.
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let result = SHOpenWithDialog(None, &info);
        CoUninitialize();
        if let Err(error) = result
            && error.code() != HRESULT::from_win32(ERROR_CANCELLED.0)
        {
            return Err(error.into());
        }
    }
    Ok(())
}

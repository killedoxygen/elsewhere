//! One worker and one replaceable request per document. Turning through a
//! thousand pages must never enqueue a thousand renders.
use crate::model::{Event, Model, Preview, Sender};
use anyhow::Result;
use engine::preview::pdf::Document;
use gpui::RenderImage;
use std::{collections::VecDeque, sync::Arc, time::Duration};
use tokio::{runtime::Runtime, sync::watch, task::JoinHandle};

const KEPT: usize = 4;

pub struct Pdf {
    token: u64,
    pub pages: u32,
    pub page: u32,
    pub fit_width: bool,
    pub jump: Option<String>,
    wheel: f32,
    ahead: bool,
    prefetch: bool,
    cache: VecDeque<(u32, Arc<RenderImage>)>,
    failed: Option<u32>,
    request: watch::Sender<Option<(u32, bool)>>,
    work: JoinHandle<()>,
}

impl Drop for Pdf {
    fn drop(&mut self) {
        self.work.abort();
    }
}

async fn render_pages(
    token: u64,
    mut document: Box<Document>,
    mut next: watch::Receiver<Option<(u32, bool)>>,
    send: Sender,
) {
    loop {
        let wanted = *next.borrow_and_update();
        let Some((page, speculative)) = wanted else {
            if next.changed().await.is_err() {
                break;
            }
            continue;
        };
        if speculative {
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(60)) => (),
                _ = next.changed() => continue,
            }
        }
        // Let cheap pages finish and enter the cache. A slow page should
        // yield to a jump, even when waiting for a distant server.
        let result = tokio::select! {
            result = document.render(page) => Some(result),
            _ = async {
                tokio::time::sleep(Duration::from_millis(120)).await;
                let _ = next.wait_for(|r| r.is_none_or(|(p, _)| p != page)).await;
            }, if document.can_restart() => None,
        };
        // A trap or a cancelled call can leave the guest halfway through
        // a render. Only the host's read cache survives a restart.
        if document.interrupted() {
            if !document.can_restart() {
                drop(next);
                if let Some(result) = result {
                    send.send(Event::PdfPage(token, page, result));
                }
                break;
            }
            match document.restart().await {
                Ok(fresh) => document = fresh,
                Err(error) => {
                    drop(next);
                    send.send(Event::PdfPage(token, page, Err(error)));
                    break;
                }
            }
        }
        let latest = *next.borrow_and_update();
        if let Some(result) = result {
            send.send(Event::PdfPage(token, page, result));
            if latest.is_some_and(|(p, _)| p == page) && next.changed().await.is_err() {
                break;
            }
        }
    }
}

impl Pdf {
    pub(super) fn start(
        token: u64,
        document: Box<Document>,
        runtime: &Runtime,
        send: Sender,
    ) -> Box<Self> {
        let pages = document.pages();
        // A speculative render must never cost the user their unlocked
        // session. The worker has no password to recover from a trap.
        let prefetch = document.can_restart();
        let (request, next) = watch::channel(Some((0, false)));
        let work = runtime.spawn(render_pages(token, document, next, send));
        Box::new(Self {
            token,
            pages,
            page: 0,
            fit_width: false,
            jump: None,
            wheel: 0.,
            ahead: true,
            prefetch,
            cache: VecDeque::new(),
            failed: None,
            request,
            work,
        })
    }

    pub fn image(&self) -> Option<&Arc<RenderImage>> {
        self.cache
            .iter()
            .find(|(i, _)| *i == self.page)
            .map(|(_, image)| image)
    }

    pub fn status(&self) -> &'static str {
        if self.request.is_closed() {
            "Couldn’t continue reading this PDF. Reopen the preview."
        } else if self.failed == Some(self.page) {
            "Couldn’t render this page. Try another page."
        } else {
            "Rendering page…"
        }
    }

    fn schedule(&self) {
        let wanted = if self.image().is_none() {
            Some((self.page, false))
        } else if self.prefetch {
            // Warm just the adjacent page in the direction of travel.
            self.page
                .checked_add_signed(if self.ahead { 1 } else { -1 })
                .filter(|&p| p < self.pages && !self.cache.iter().any(|(i, _)| *i == p))
                .map(|p| (p, true))
        } else {
            None
        };
        self.request.send_if_modified(|old| {
            if *old == wanted {
                return false;
            }
            *old = wanted;
            true
        });
    }

    fn go(&mut self, page: u32) {
        self.jump = None;
        let page = page.min(self.pages - 1);
        if self.page != page {
            self.ahead = page > self.page;
            self.page = page;
            if let Some(i) = self.cache.iter().position(|(p, _)| *p == page) {
                let hit = self.cache.remove(i).unwrap();
                self.cache.push_front(hit);
            }
            self.schedule();
        }
    }

    pub fn wheel(&mut self, delta: f32) {
        if self.wheel.signum() != delta.signum() {
            self.wheel = 0.;
        }
        self.wheel += delta;
        if self.wheel.abs() >= 80. {
            self.key(if delta > 0. { "up" } else { "down" });
        }
    }

    pub fn key(&mut self, key: &str) -> bool {
        self.wheel = 0.;
        match key {
            "home" => self.go(0),
            "end" => self.go(self.pages - 1),
            "up" | "pageup" => self.go(self.page.saturating_sub(1)),
            "down" | "pagedown" => self.go(self.page + 1),
            "escape" if self.jump.is_some() => self.jump = None,
            "backspace" if let Some(number) = &mut self.jump => {
                number.pop();
            }
            "enter" if let Some(number) = self.jump.take() => {
                if let Ok(page) = number.parse::<u32>() {
                    self.go(page.saturating_sub(1));
                }
            }
            "g" => self.jump = Some(String::new()),
            digit if digit.len() == 1 && digit.as_bytes()[0].is_ascii_digit() => {
                let number = self.jump.get_or_insert_default();
                if number.len() < 10 {
                    number.push_str(digit);
                }
            }
            _ => return false,
        }
        true
    }

    fn accept(&mut self, page: u32, frame: image::Frame) {
        if self.failed == Some(page) {
            self.failed = None;
        }
        self.cache.retain(|(p, _)| *p != page);
        // A late prefetch must never evict the page currently on screen.
        let at = usize::from(page != self.page && !self.cache.is_empty());
        self.cache
            .insert(at, (page, Arc::new(RenderImage::new([frame]))));
        self.cache.truncate(KEPT);
        if self.page == page {
            self.schedule();
        }
    }
}

impl Model {
    pub(in crate::model) fn pdf_ready(
        &mut self,
        token: u64,
        page: u32,
        result: Result<image::Frame>,
    ) {
        for slot in &mut self.preview {
            if let Preview::Pdf(pdf) = slot
                && pdf.token == token
            {
                match result {
                    Ok(frame) => pdf.accept(page, frame),
                    Err(_) => pdf.failed = Some(page),
                }
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unlocked_preview_skips_prefetch_and_can_navigate_past_a_bad_page() -> Result<()> {
        use engine::{
            preview::{self, Content},
            transfer::{Node, Pool},
        };
        let runtime = Runtime::new()?;
        let tmp = tempfile::tempdir()?;
        let path = tmp.path().join("locked.pdf");
        std::fs::write(
            &path,
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/crates/engine/src/preview/pdf/fixtures/locked.pdf"
            )),
        )?;
        let Content::LockedPdf(locked, _) =
            runtime.block_on(preview::read(Node::Local(path), Pool::new()))?
        else {
            panic!("expected a locked PDF");
        };
        let Content::Pdf(document) =
            runtime.block_on(locked.unlock(String::from("fixture").into()))?
        else {
            panic!("expected an unlocked PDF");
        };
        let (events, rx) = std::sync::mpsc::channel();
        let (wake, _wake) = async_channel::bounded(1);
        let mut pdf = Pdf::start(1, document, &runtime, Sender { events, wake });
        let frame = |expected| -> Result<image::Frame> {
            let Event::PdfPage(1, page, result) = rx.recv_timeout(Duration::from_secs(10))? else {
                panic!("expected a page");
            };
            assert_eq!(page, expected);
            result
        };
        pdf.accept(0, frame(0)?);
        assert_eq!(*pdf.request.borrow(), None);
        pdf.key("down");
        assert!(frame(1).is_err());
        assert!(!pdf.request.is_closed());
        pdf.key("end");
        pdf.accept(2, frame(2)?);
        assert!(pdf.image().is_some());
        Ok(())
    }

    #[tokio::test]
    async fn jumps_replace_pending_work_and_cached_pages_survive_late_frames() {
        let (request, mut next) = watch::channel(Some((0, false)));
        let mut pdf = Pdf {
            token: 1,
            pages: 5000,
            page: 0,
            fit_width: false,
            jump: None,
            wheel: 0.,
            ahead: true,
            prefetch: true,
            cache: VecDeque::new(),
            failed: None,
            request,
            work: tokio::spawn(std::future::pending()),
        };
        let frame = || image::Frame::new(image::RgbaImage::new(1, 1));
        pdf.accept(0, frame());
        assert_eq!(*next.borrow_and_update(), Some((1, true)));
        for key in ["down", "pagedown", "4", "9", "9", "9", "enter"] {
            assert!(pdf.key(key));
        }
        assert_eq!(*next.borrow_and_update(), Some((4998, false)));
        assert!(pdf.image().is_none());
        pdf.accept(1, frame());
        assert!(pdf.image().is_none());
        pdf.accept(4998, frame());
        assert_eq!(*next.borrow_and_update(), Some((4999, true)));
        pdf.accept(4999, frame());
        pdf.key("end");
        pdf.key("down");
        assert_eq!(pdf.page, 4999);
        let last = pdf.image().unwrap().clone();
        for page in 10..50 {
            pdf.accept(page, frame());
        }
        assert!(Arc::ptr_eq(pdf.image().unwrap(), &last));
        assert_eq!(pdf.cache.len(), KEPT);
        pdf.key("home");
        pdf.wheel(80.);
        assert_eq!(pdf.page, 0);
        pdf.wheel(-40.);
        pdf.wheel(-40.);
        assert_eq!(pdf.page, 1);
        drop(pdf);
        assert!(next.changed().await.is_ok());
        assert!(next.changed().await.is_err());
    }
}

//! Keep the originating drag event until AppKit can be given real file URLs.
use super::Outgoing;
use gpui::{App, Task, Window};
use objc2::{
    AnyThread, MainThreadMarker, msg_send,
    runtime::{AnyObject, ProtocolObject},
};
use objc2_app_kit::{
    NSApplication, NSDraggingItem, NSEvent, NSPasteboardWriting, NSView, NSWorkspace,
};
use objc2_foundation::{NSArray, NSPoint, NSRect, NSSize, NSURL};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

pub(super) fn start(files: Outgoing, w: &Window, cx: &App) -> Option<Task<()>> {
    let app = NSApplication::sharedApplication(MainThreadMarker::new()?);
    let event = app.currentEvent()?;
    let window = w.window_handle();
    Some(cx.spawn(async move |cx| {
        let Some(paths) = files.resolve().await else { return };
        let _ = window.update(cx, |_, w, cx| {
            if NSEvent::pressedMouseButtons() & 1 == 0 {
                return;
            }
            let at = event.locationInWindow();
            let frame = NSRect::new(NSPoint::new(at.x - 16., at.y - 16.), NSSize::new(32., 32.));
            let mut items = Vec::new();
            for (path, folder) in paths.paths.entries() {
                let url = if *folder { NSURL::from_directory_path(path) } else { NSURL::from_file_path(path) };
                let Some(url) = url else { return };
                let writer = ProtocolObject::<dyn NSPasteboardWriting>::from_ref(&*url);
                let item = NSDraggingItem::initWithPasteboardWriter(NSDraggingItem::alloc(), writer);
                let Some(path) = url.path() else { return };
                let icon = NSWorkspace::sharedWorkspace().iconForFile(&path);
                // SAFETY: AppKit accepts an NSImage as the item's image contents.
                unsafe { item.setDraggingFrame_contents(frame, Some(&icon)) };
                items.push(item);
            }
            if !cx.stop_active_drag(w) {
                return;
            }
            let Ok(handle) = HasWindowHandle::window_handle(w) else { return };
            let RawWindowHandle::AppKit(raw) = handle.as_raw() else { return };
            let items = NSArray::from_retained_slice(&items);
            // SAFETY: GPUI lends its NSView on the main thread. Its window
            // implements NSDraggingSource and receives the end-of-drag callback.
            unsafe {
                let view = raw.ns_view.cast::<NSView>().as_ref();
                let Some(source) = view.window() else { return };
                let session: *mut AnyObject = msg_send![view, beginDraggingSessionWithItems: &*items, event: &*event, source: &*source];
                if !session.is_null() && let Some(keep) = paths.keep { keep(); }
            }
        });
    }))
}

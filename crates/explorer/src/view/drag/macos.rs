//! Keep the originating drag event until AppKit can be given real file URLs.
use super::Outgoing;
use gpui::{App, Task, Window};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, Message, define_class, msg_send,
    rc::Retained, runtime::ProtocolObject, sel,
};
use objc2_app_kit::{
    NSApplication, NSDragOperation, NSDraggingContext, NSDraggingItem, NSDraggingSession,
    NSDraggingSource, NSEvent, NSPasteboardWriting, NSView, NSWindow, NSWorkspace,
};
use objc2_foundation::{NSArray, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSURL};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

struct SourceState {
    window: Retained<NSWindow>,
    finished: async_channel::Sender<bool>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements. AppKit calls this
    // source only on the main thread.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[ivars = SourceState]
    struct ElsewhereDragSource;

    // SAFETY: NSObject supplies the NSObjectProtocol methods.
    unsafe impl NSObjectProtocol for ElsewhereDragSource {}

    // SAFETY: Both signatures match NSDraggingSource. The files are copies.
    unsafe impl NSDraggingSource for ElsewhereDragSource {
        #[unsafe(method(draggingSession:sourceOperationMaskForDraggingContext:))]
        fn mask(
            &self,
            _session: &NSDraggingSession,
            _context: NSDraggingContext,
        ) -> NSDragOperation {
            NSDragOperation::Copy
        }

        #[unsafe(method(draggingSession:endedAtPoint:operation:))]
        fn ended(&self, session: &NSDraggingSession, point: NSPoint, operation: NSDragOperation) {
            let state = self.ivars();
            // GPUI's window also needs the callback to end synthetic mouse events.
            if state
                .window
                .respondsToSelector(sel!(draggingSession:endedAtPoint:operation:))
            {
                // SAFETY: Forward the original AppKit arguments to GPUI's NSDraggingSource.
                unsafe {
                    let _: () = msg_send![&*state.window, draggingSession: session, endedAtPoint: point, operation: operation];
                }
            }
            let _ = state.finished.try_send(operation != NSDragOperation::None);
        }
    }
);

pub(super) fn start(files: Outgoing, w: &Window, cx: &App) -> Option<Task<()>> {
    let mtm = MainThreadMarker::new()?;
    let app = NSApplication::sharedApplication(mtm);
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
            let Some(keep) = paths.keep else { return };
            let Ok(handle) = HasWindowHandle::window_handle(w) else { return };
            let RawWindowHandle::AppKit(raw) = handle.as_raw() else { return };
            // SAFETY: GPUI lends its NSView on the main thread. Retain it
            // across the handoff, which releases the original GPUI drag.
            let view = unsafe { raw.ns_view.cast::<NSView>().as_ref() }.retain();
            let Some(window) = view.window() else { return };
            let (finished, result) = async_channel::bounded(1);
            let source = ElsewhereDragSource::alloc(mtm).set_ivars(SourceState { window, finished });
            // SAFETY: NSObject's designated initializer takes no arguments.
            let source: Retained<ElsewhereDragSource> = unsafe { msg_send![super(source), init] };
            let items = NSArray::from_retained_slice(&items);
            if !cx.stop_active_drag(w) {
                return;
            }
            // SAFETY: The source implements NSDraggingSource. Allow nil if
            // AppKit cannot begin the session.
            let session: Option<Retained<NSDraggingSession>> = unsafe {
                msg_send![&*view, beginDraggingSessionWithItems: &*items, event: &*event, source: &*source]
            };
            if session.is_some() {
                // The original drag task is cancelled at handoff. Keep the
                // source and export alive independently until AppKit finishes.
                cx.spawn(async move |_| {
                    if let Ok(true) = result.recv().await {
                        keep();
                    }
                    drop(source);
                }).detach();
            }
        });
    }))
}

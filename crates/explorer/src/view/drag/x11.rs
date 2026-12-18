//! An XDND source for GPUI's X11 backend. GPUI keeps its pointer grab
//! and the original drag. A separate X connection owns only XdndSelection,
//! so servicing a browser's requests never blocks rendering or uses CLIPBOARD.
use super::Outgoing;
use anyhow::Result;
use gpui::Window as GpuiWindow;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
    sync::{
        Mutex, TryLockError,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    task::{Context, Poll, Waker},
    time::{Duration, Instant},
};
use x11rb::{
    NONE,
    connection::Connection,
    protocol::{Event, xproto::*},
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

type Position = (i16, i16);

fn position(w: &GpuiWindow) -> Position {
    let point = w.mouse_position().scale(w.scale_factor());
    (
        point.x.as_f32().round() as i16,
        point.y.as_f32().round() as i16,
    )
}

enum Pointer {
    Move(Position),
    Release(Position),
}

// Only the drag owns the sender. Escape or returning to the window closes
// the channel without a Release, even if a refresh replaced the source row.
pub(super) struct Source(Option<Rc<Sender<Pointer>>>);

#[derive(Default)]
pub(in crate::view) struct Release(RefCell<Weak<Sender<Pointer>>>);

impl Release {
    pub(super) fn finish(&self, w: &GpuiWindow) {
        if let Some(tx) = self.0.take().upgrade() {
            let _ = tx.send(Pointer::Release(position(w)));
        }
    }
}

impl Source {
    pub(super) fn start(
        paths: Option<Outgoing>,
        w: &GpuiWindow,
        release: &Release,
        report: impl Fn(String) + Send + 'static,
    ) -> Self {
        let (Some(paths), Ok(handle)) = (paths, HasWindowHandle::window_handle(w)) else {
            return Self(None);
        };
        let RawWindowHandle::Xcb(handle) = handle.as_raw() else {
            return Self(None);
        };
        let origin = handle.window.get();
        let (tx, rx) = mpsc::channel();
        let tx = Rc::new(tx);
        release.0.replace(Rc::downgrade(&tx));
        let source = Self(Some(tx));
        source.moved(w);
        std::thread::spawn(move || {
            if let Err(error) = Session::new(origin).and_then(|session| session.run(rx, paths)) {
                report(format!("Couldn’t drop files: {error}"));
            }
        });
        source
    }

    pub(super) fn moved(&self, w: &GpuiWindow) {
        if let Some(tx) = &self.0 {
            let _ = tx.send(Pointer::Move(position(w)));
        }
    }
}

x11rb::atom_manager! {
    Atoms: Cookies {
        XdndAware, XdndProxy, XdndSelection, XdndActionList, XdndActionCopy,
        XdndEnter, XdndLeave, XdndPosition, XdndStatus, XdndDrop, XdndFinished,
        TARGETS, UriList: b"text/uri-list",
    }
}

#[derive(Clone, Copy, PartialEq)]
struct Target {
    window: Window,
    proxy: Window,
    version: u32,
}

struct Session {
    x: RustConnection,
    a: Atoms,
    origin: Window,
    root: Window,
    owner: Window,
}

impl Session {
    fn new(origin: Window) -> Result<Self> {
        let (x, screen) = x11rb::connect(None)?;
        let root = x.setup().roots[screen].root;
        let a = Atoms::new(&x)?.reply()?;
        let owner = x.generate_id()?;
        x.create_window(
            0,
            owner,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        )?;
        Ok(Self {
            x,
            a,
            root,
            origin,
            owner,
        })
    }

    fn property(&self, window: Window, name: Atom, kind: AtomEnum) -> Option<u32> {
        self.x
            .get_property(false, window, name, kind, 0, 1)
            .ok()?
            .reply()
            .ok()?
            .value32()?
            .next()
    }

    // Walk through window manager frames. Some clients route all their
    // drag messages through a separate, self-identifying proxy.
    fn target(&self, (x, y): Position) -> Result<(Option<Target>, u32)> {
        let at = self
            .x
            .translate_coordinates(self.origin, self.root, x, y)?
            .reply()?;
        let point = (at.dst_x as u32) << 16 | at.dst_y as u16 as u32;
        let mut window = at.child;
        let proxy_of = |id| self.property(id, self.a.XdndProxy, AtomEnum::WINDOW);
        while window != NONE && window != self.origin {
            let proxy = proxy_of(window)
                .filter(|&p| proxy_of(p) == Some(p))
                .unwrap_or(window);
            if let Some(version) = self.property(proxy, self.a.XdndAware, AtomEnum::ATOM)
                && version >= 3
            {
                return Ok((
                    Some(Target {
                        window,
                        proxy,
                        version: version.min(5),
                    }),
                    point,
                ));
            }
            window = self
                .x
                .translate_coordinates(self.root, window, at.dst_x, at.dst_y)?
                .reply()?
                .child;
        }
        Ok((None, point))
    }

    fn send(&self, target: Target, kind: Atom, data: [u32; 4]) -> Result<()> {
        let [a, b, c, d] = data;
        let event = ClientMessageEvent::new(32, target.window, kind, [self.owner, a, b, c, d]);
        self.x
            .send_event(false, target.proxy, EventMask::NO_EVENT, event)?;
        self.x.flush()?;
        Ok(())
    }

    fn is_receiver(&self, target: Target, requestor: Window) -> bool {
        if requestor == target.window || requestor == target.proxy {
            return true;
        }
        // Toolkits use hidden requestor windows. Only accept those on the
        // same X connection as the negotiated destination or its proxy.
        let clients = x11rb::protocol::res::query_clients(&self.x)
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        clients.is_some_and(|reply| {
            reply.clients.iter().any(|client| {
                let owns = |id| id & !client.resource_mask == client.resource_base;
                owns(requestor) && (owns(target.window) || owns(target.proxy))
            })
        })
    }

    fn serve(&self, r: SelectionRequestEvent, uris: Option<&str>) -> Result<()> {
        let mut property = if r.property == NONE {
            r.target
        } else {
            r.property
        };
        if r.target == self.a.UriList
            && let Some(uris) = uris
        {
            self.x.change_property8(
                PropMode::REPLACE,
                r.requestor,
                property,
                r.target,
                uris.as_bytes(),
            )?;
        } else if r.target == self.a.TARGETS {
            self.x.change_property32(
                PropMode::REPLACE,
                r.requestor,
                property,
                AtomEnum::ATOM,
                &[self.a.UriList, self.a.TARGETS],
            )?;
        } else {
            property = NONE;
        }
        self.x.send_event(
            false,
            r.requestor,
            EventMask::NO_EVENT,
            SelectionNotifyEvent {
                response_type: SELECTION_NOTIFY_EVENT,
                sequence: 0,
                time: r.time,
                requestor: r.requestor,
                selection: r.selection,
                target: r.target,
                property,
            },
        )?;
        self.x.flush()?;
        Ok(())
    }

    fn run(self, rx: Receiver<Pointer>, paths: Outgoing) -> Result<()> {
        // All panes and windows share one XdndSelection. Keep it through
        // XdndFinished, including the download after the button was released.
        static SELECTION: Mutex<()> = Mutex::new(());
        let mut first = None;
        let mut queued = None;
        let mut deadline = None;
        let tick = Duration::from_millis(16);
        let _selection = loop {
            match SELECTION.try_lock() {
                Ok(guard) => break guard,
                Err(TryLockError::Poisoned(e)) => break e.into_inner(),
                Err(TryLockError::WouldBlock) => {}
            }
            if let Some(until) = deadline {
                if Instant::now() >= until {
                    anyhow::bail!("Another drop is in progress. Try again when it finishes.");
                }
                std::thread::sleep(tick);
                continue;
            }
            // Coalesce motion and still honor Escape or reentry immediately.
            let event = match rx.recv_timeout(tick) {
                Ok(event) => rx.try_iter().last().unwrap_or(event),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            };
            first = Some(event);
            if let Some(Pointer::Release(pos)) = first {
                // Only this worker waits. Never send a queued drop to a
                // different window or to a different point on the desktop.
                let (Some(target), point) = self.target(pos)? else {
                    return Ok(());
                };
                queued = Some((target, point));
                deadline = Some(Instant::now() + Duration::from_millis(500));
            }
        };
        self.drag(rx, paths, first, queued)
    }

    fn drag(
        self,
        rx: Receiver<Pointer>,
        paths: Outgoing,
        mut first: Option<Pointer>,
        queued: Option<(Target, u32)>,
    ) -> Result<()> {
        self.x
            .set_selection_owner(self.owner, self.a.XdndSelection, x11rb::CURRENT_TIME)?;
        self.x.change_property32(
            PropMode::REPLACE,
            self.owner,
            self.a.XdndActionList,
            AtomEnum::ATOM,
            &[self.a.XdndActionCopy],
        )?;
        // The property change supplies a server timestamp no earlier than
        // our selection ownership, including on the very first position.
        self.x.sync()?;
        let mut files = std::pin::pin!(paths.resolve());
        let mut uris = None;
        let mut keep = None;
        let mut requests = Vec::new();
        let a = &self.a;
        let mut target: Option<Target> = None;
        let mut time = x11rb::CURRENT_TIME;
        let mut last = None;
        let mut last_point = 0;
        let mut retries = 0;
        let mut accepted = Some(false);
        let mut pending = None;
        let mut released = None;
        let mut dropped = false;
        let tick = Duration::from_millis(8);
        'session: loop {
            while let Some(event) = self.x.poll_for_event()? {
                match event {
                    Event::PropertyNotify(e) => time = e.time,
                    Event::SelectionClear(_) if dropped => break 'session,
                    Event::SelectionClear(_) => return Ok(()),
                    Event::SelectionRequest(r)
                        if r.selection == a.XdndSelection && r.owner == self.owner =>
                    {
                        if r.target == a.UriList
                            && !target.is_some_and(|t| self.is_receiver(t, r.requestor))
                        {
                            self.serve(r, None)?;
                        } else if r.target == a.UriList && uris.is_none() {
                            requests.push(r);
                        } else {
                            self.serve(r, uris.as_deref())?;
                        }
                    }
                    Event::ClientMessage(e)
                        if e.window == self.owner
                            && e.format == 32
                            && target.is_some_and(|t| t.window == e.data.as_data32()[0]) =>
                    {
                        if e.type_ == a.XdndFinished && dropped {
                            if target.is_some_and(|t| t.version >= 5)
                                && e.data.as_data32()[1] & 1 == 0
                            {
                                return Ok(());
                            }
                            break 'session;
                        }
                        if e.type_ == a.XdndStatus && accepted.is_none() {
                            if let (Some(t), Some(point)) = (target, pending.take()) {
                                self.send(t, a.XdndPosition, [0, point, time, a.XdndActionCopy])?;
                            } else {
                                accepted = Some(e.data.as_data32()[1] & 1 != 0);
                            }
                        }
                    }
                    _ => {}
                }
            }

            // Some targets read on hover, others ask only after XdndDrop.
            // Defer both replies and the drop until the whole batch is ready.
            // The pointer loop also polls the download, so Escape and reentry
            // can still close the session while the network is busy.
            if uris.is_none()
                && (!requests.is_empty() || (released.is_some() && accepted == Some(true)))
                && let Poll::Ready(result) =
                    files.as_mut().poll(&mut Context::from_waker(Waker::noop()))
            {
                if let Some(ready) = result {
                    uris = Some(super::uris(ready.paths)?);
                    keep = ready.keep;
                }
                for request in requests.drain(..) {
                    self.serve(request, uris.as_deref())?;
                }
                if uris.is_none() {
                    if let Some(t) = target {
                        self.send(t, a.XdndLeave, [0; 4])?;
                    }
                    return Ok(());
                }
                if released.is_some() {
                    released = Some(Instant::now());
                }
            }

            // Bound the protocol round trips, never the download itself.
            if let Some(start) = released {
                let elapsed = Instant::now().duration_since(start);
                if dropped {
                    if elapsed > Duration::from_secs(5) {
                        break;
                    }
                    std::thread::sleep(tick);
                    continue;
                }
                let Some(t) = target else { return Ok(()) };
                // Chromium can reject the initial position while its renderer
                // is processing dragenter. Recheck the same point after it
                // has read the files, even if the pointer never moved again.
                if requests.is_empty() && accepted != Some(true) {
                    if elapsed > Duration::from_secs(1) || (accepted == Some(false) && retries == 3)
                    {
                        return self.send(t, a.XdndLeave, [0; 4]);
                    }
                    if accepted == Some(false)
                        && elapsed >= Duration::from_millis(80 * (retries + 1))
                    {
                        self.send(t, a.XdndPosition, [0, last_point, time, a.XdndActionCopy])?;
                        accepted = None;
                        retries += 1;
                    }
                }
                if accepted == Some(true) && uris.is_some() {
                    self.send(t, a.XdndDrop, [0, time, 0, 0])?;
                    dropped = true;
                    released = Some(Instant::now());
                }
                std::thread::sleep(tick);
                continue;
            }

            let next = match first
                .take()
                .map(Ok)
                .unwrap_or_else(|| rx.recv_timeout(tick))
            {
                Ok(event) => rx.try_iter().last().unwrap_or(event),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    for request in requests.drain(..) {
                        self.serve(request, None)?;
                    }
                    if let Some(t) = target {
                        self.send(t, a.XdndLeave, [0; 4])?;
                    }
                    return Ok(());
                }
            };
            let pos = match next {
                Pointer::Move(pos) => pos,
                Pointer::Release(pos) => {
                    released = Some(Instant::now());
                    pos
                }
            };
            if released.is_none() && last == Some(pos) {
                continue;
            }
            let (over, point) = self.target(pos)?;
            if let Some((expected, at)) = queued
                && (over != Some(expected) || point != at)
            {
                return Ok(());
            }
            // Stacking and window origins can change under a still pointer.
            if last.is_some() && target == over && last_point == point {
                continue;
            }
            last = Some(pos);
            last_point = point;
            if target != over {
                for request in requests.drain(..) {
                    self.serve(request, None)?;
                }
                if let Some(t) = target {
                    self.send(t, a.XdndLeave, [0; 4])?;
                }
                target = over;
                pending = None;
                accepted = Some(false);
                if let Some(t) = over {
                    self.send(t, a.XdndEnter, [t.version << 24, a.UriList, 0, 0])?;
                }
            }
            if let Some(t) = target {
                // XDND status replies have no sequence number. Keep at most
                // one position outstanding so only the final reply can drop.
                if accepted.take().is_some() {
                    self.send(t, a.XdndPosition, [0, point, time, a.XdndActionCopy])?;
                } else {
                    pending = Some(point);
                }
            }
        }
        // Versions 3 and 4 have no success bit. A receiver may also start
        // reading without ever sending Finished. Preserve those files.
        if let Some(keep) = keep {
            keep();
        }
        Ok(())
    }
}

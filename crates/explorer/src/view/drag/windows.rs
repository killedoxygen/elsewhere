//! GPUI initializes OLE on the UI thread. Let the Windows Shell provide
//! IDataObject (including CF_HDROP), the drag image and the drop source.
use super::Outgoing;
use gpui::{App, FileDragPaths, Task, Window};
use windows::{
    Win32::{
        System::{Com::IDataObject, Ole::DROPEFFECT_COPY},
        UI::{
            Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, VK_LBUTTON},
            Shell::{
                BHID_DataObject, Common::ITEMIDLIST, ILFree, SHCreateShellItemArrayFromIDLists,
                SHDoDragDrop, SHParseDisplayName,
            },
        },
    },
    core::{HSTRING, Result},
};

pub(super) fn start(paths: Outgoing, w: &Window, cx: &App) -> Task<()> {
    // OLE runs a nested message loop. Wait until GPUI has returned from
    // dispatching the mouse move and put back the window's input callback.
    let window = w.window_handle();
    cx.spawn(async move |cx| {
        let Some(paths) = paths.resolve().await else {
            return;
        };
        let result = drag(paths.paths, || {
            window
                .update(cx, |_, w, cx| {
                    // SAFETY: this reads the button state on the window's UI thread.
                    unsafe { GetKeyState(VK_LBUTTON.0.into()) < 0 && cx.stop_active_drag(w) }
                })
                .unwrap_or(false)
        });
        match result {
            Ok(true) => {
                if let Some(keep) = paths.keep {
                    keep();
                }
            }
            Ok(false) => {}
            Err(error) => eprintln!("Could not start file drag: {error}"),
        }
    })
}

#[derive(Default)]
struct Ids(Vec<*const ITEMIDLIST>);

impl Drop for Ids {
    fn drop(&mut self) {
        for &id in &self.0 {
            // SAFETY: each successful parse gives us one owned item ID list.
            unsafe { ILFree(Some(id)) };
        }
    }
}

fn drag(paths: FileDragPaths, handoff: impl FnOnce() -> bool) -> Result<bool> {
    let mut ids = Ids::default();
    // SAFETY: the paths are NUL-terminated UTF-16. Keep all parsed IDs and
    // COM objects alive until the synchronous Shell operation returns.
    unsafe {
        for (path, _) in paths.entries() {
            let mut id = std::ptr::null_mut();
            SHParseDisplayName(&HSTRING::from(path.as_os_str()), None, &mut id, 0, None)?;
            ids.0.push(id);
        }
        let items = SHCreateShellItemArrayFromIDLists(&ids.0)?;
        let data: IDataObject = items.BindToHandler(None, &BHID_DataObject)?;
        // A vanished item can fail Shell preparation. Leave GPUI in control
        // until the whole batch is ready, then let OLE take mouse capture.
        if !handoff() {
            return Ok(false);
        }
        let _ = ReleaseCapture();
        Ok(SHDoDragDrop(None, &data, None, DROPEFFECT_COPY)? == DROPEFFECT_COPY)
    }
}

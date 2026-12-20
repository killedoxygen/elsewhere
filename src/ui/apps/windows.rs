use super::Application;
use anyhow::{Context, Result};
use std::{collections::HashSet, path::Path};
use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, RPC_E_CHANGED_MODE},
        System::Com::*,
        UI::Shell::*,
    },
    core::{HRESULT, HSTRING, PCWSTR, PWSTR},
};

pub type Id = String;

pub(super) fn default_app(path: &Path) -> Option<String> {
    let extension = HSTRING::from(format!(".{}", path.extension()?.to_str()?));
    let mut buffer = [0; 1024];
    let mut len = buffer.len() as u32;
    // SAFETY: len counts UTF-16 units including the terminator. S_FALSE means
    // the buffer was too small and contains no usable value.
    let hr = unsafe {
        AssocQueryStringW(
            ASSOCF_INIT_IGNOREUNKNOWN,
            ASSOCSTR_FRIENDLYAPPNAME,
            &extension,
            PCWSTR::null(),
            Some(PWSTR(buffer.as_mut_ptr())),
            &mut len,
        )
    };
    (hr.0 == 0 && len > 1).then(|| String::from_utf16_lossy(&buffer[..len as usize - 1]))
}

/// Keep shell objects on the calling thread. A pool worker may already have
/// an apartment, while launch and the full picker run on dedicated threads.
fn with_com<T>(f: impl FnOnce() -> Result<T>) -> Result<T> {
    // SAFETY: balance only our own successful initialization, after f drops
    // its COM references.
    unsafe {
        let init = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        if init == RPC_E_CHANGED_MODE {
            return f();
        }
        init.ok()?;
        let result = f();
        CoUninitialize();
        result
    }
}

fn handlers(path: &Path) -> Result<impl Iterator<Item = (Id, IAssocHandler)>> {
    let ext = path
        .extension()
        .and_then(|s| s.to_str())
        .context("No file extension.")?;
    let extension = HSTRING::from(format!(".{ext}"));
    // SAFETY: enumerate one handler at a time in the current COM apartment.
    let list = unsafe { SHAssocEnumHandlers(&extension, ASSOC_FILTER_RECOMMENDED)? };
    Ok(std::iter::from_fn(move || {
        let mut next = [None];
        let mut count = 0;
        unsafe { list.Next(&mut next, Some(&mut count)).ok()? };
        next[0].take()
    })
    .filter_map(|handler| {
        // SAFETY: GetName transfers ownership of its string to the caller.
        let id = unsafe { shell_string(handler.GetName().ok()?) }?;
        Some((id, handler))
    }))
}

/// # Safety
/// The pointer must be null or an owned, task-allocated string from IAssocHandler.
unsafe fn shell_string(value: PWSTR) -> Option<String> {
    if value.is_null() {
        return None;
    }
    // SAFETY: IAssocHandler returns a task-allocated, terminated string.
    unsafe {
        let text = value.to_string().ok();
        CoTaskMemFree(Some(value.0.cast()));
        text.filter(|s| !s.is_empty())
    }
}

pub(super) fn choices(path: &Path, _: bool) -> Vec<Application> {
    with_com(|| {
        let default = default_app(path);
        let mut seen = HashSet::new();
        Ok(handlers(path)?
            .filter_map(|(id, handler)| {
                // SAFETY: GetUIName transfers ownership just like GetName.
                let name = unsafe { shell_string(handler.GetUIName().ok()?) }?;
                seen.insert(id.clone()).then_some(Application {
                    id,
                    default: default.as_ref() == Some(&name),
                    name,
                })
            })
            .collect())
    })
    .unwrap_or_default()
}

pub fn launch(path: &Path, id: &str) -> Result<()> {
    with_com(|| {
        let (_, handler) = handlers(path)?
            .find(|(name, _)| name == id)
            .context("This application is no longer installed.")?;
        // SAFETY: the shell constructs the single-file data object and invokes
        // the chosen association in the same apartment.
        unsafe {
            let file: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None)?;
            let data: IDataObject = file.BindToHandler(None, &BHID_DataObject)?;
            handler.Invoke(&data)?;
        }
        Ok(())
    })
}

pub fn choose(path: &Path) -> Result<()> {
    let file = HSTRING::from(path);
    let info = OPENASINFO {
        pcszFile: PCWSTR(file.as_ptr()),
        oaifInFlags: OAIF_EXEC,
        ..Default::default()
    };
    with_com(|| {
        // SAFETY: keep the file path alive until the modal dialog closes.
        if let Err(error) = unsafe { SHOpenWithDialog(None, &info) }
            && error.code() != HRESULT::from_win32(ERROR_CANCELLED.0)
        {
            return Err(error.into());
        }
        Ok(())
    })
}

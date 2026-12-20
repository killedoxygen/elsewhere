use anyhow::Result;
use std::{ffi::OsStr, os::windows::ffi::OsStrExt, path::Path};
use windows::{
    Win32::{Foundation::ERROR_CANCELLED, System::Com::*, UI::Shell::*},
    core::{HRESULT, HSTRING, PCWSTR, PWSTR},
};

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

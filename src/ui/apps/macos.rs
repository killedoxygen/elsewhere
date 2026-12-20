use super::Application;
use anyhow::{Context, Result};
use block2::RcBlock;
use objc2::rc::autoreleasepool;
use objc2_app_kit::{NSRunningApplication, NSWorkspace, NSWorkspaceOpenConfiguration};
use objc2_foundation::{NSArray, NSError, NSFileManager, NSURL};
use std::path::{Path, PathBuf};

pub type Id = PathBuf;

fn display_name(app: &NSURL) -> Option<String> {
    let path = app.path()?;
    let name = NSFileManager::defaultManager()
        .displayNameAtPath(&path)
        .to_string();
    Some(name.strip_suffix(".app").unwrap_or(&name).to_owned())
}

pub(super) fn default_app(path: &Path) -> Option<String> {
    autoreleasepool(|_| {
        let file = NSURL::from_path(path, false, None)?;
        let app = NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&file)?;
        display_name(&app)
    })
}

pub(super) fn choices(path: &Path, _: bool) -> Vec<Application> {
    autoreleasepool(|_| {
        let Some(file) = NSURL::from_path(path, false, None) else {
            return vec![];
        };
        let workspace = NSWorkspace::sharedWorkspace();
        let default = workspace.URLForApplicationToOpenURL(&file);
        let mut seen = std::collections::HashSet::new();
        default
            .iter()
            .cloned()
            .chain(workspace.URLsForApplicationsToOpenURL(&file).iter())
            .filter_map(|app| {
                let id = app.to_file_path()?;
                if !seen.insert(id.clone()) {
                    return None;
                }
                Some(Application {
                    id,
                    name: display_name(&app)?,
                    default: default.as_ref() == Some(&app),
                })
            })
            .collect()
    })
}

pub fn launch(path: &Path, app: &Path) -> Result<()> {
    autoreleasepool(|_| {
        anyhow::ensure!(
            app.extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("app")),
            "Choose an application."
        );
        let app = NSURL::from_path(app, true, None).context("Invalid application URL")?;
        let file = NSURL::from_path(path, false, None).context("Invalid file URL")?;
        let (send, receive) = std::sync::mpsc::channel();
        let done = RcBlock::new(move |_: *mut NSRunningApplication, err: *mut NSError| {
            // SAFETY: the completion block borrows this error for the duration of the callback.
            let error = unsafe { err.as_ref() }.map(|e| e.localizedDescription().to_string());
            let _ = send.send(error);
        });
        NSWorkspace::sharedWorkspace()
            .openURLs_withApplicationAtURL_configuration_completionHandler(
                &NSArray::from_retained_slice(&[file]),
                &app,
                &NSWorkspaceOpenConfiguration::configuration(),
                Some(&done),
            );
        if let Some(error) = receive.recv()? {
            anyhow::bail!(error)
        }
        Ok(())
    })
}

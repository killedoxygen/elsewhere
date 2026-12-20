use super::{Application, Artwork, Icons, Opener};
use anyhow::{Context, Result};
use block2::RcBlock;
use objc2::{AnyThread, rc::autoreleasepool};
use objc2_app_kit::{
    NSBitmapImageFileType, NSBitmapImageRep, NSRunningApplication, NSWorkspace,
    NSWorkspaceOpenConfiguration,
};
use objc2_foundation::{
    NSArray, NSDictionary, NSError, NSFileManager, NSRect, NSSize, NSString, NSURL,
};
use std::path::{Path, PathBuf};

pub type Id = PathBuf;

fn artwork(path: &NSString) -> Option<Artwork> {
    let image = NSWorkspace::sharedWorkspace().iconForFile(path);
    let mut bounds = NSRect::new(Default::default(), NSSize::new(48., 48.));
    // SAFETY: AppKit may update the local bounds. No hints or format-specific
    // properties are passed. The returned bytes are copied before leaving the pool.
    let bytes = unsafe {
        let cg = image.CGImageForProposedRect_context_hints(&mut bounds, None, None)?;
        NSBitmapImageRep::initWithCGImage(NSBitmapImageRep::alloc(), &cg)
            .representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new())?
    };
    Some(kit::image_frame(
        image::load_from_memory(&bytes.to_vec())
            .ok()?
            .thumbnail(48, 48)
            .into_rgba8(),
    ))
}

fn describe(app: &NSURL, default: bool, icons: &Icons) -> Option<Application> {
    let path = app.path()?;
    let id = app.to_file_path()?;
    let name = NSFileManager::defaultManager()
        .displayNameAtPath(&path)
        .to_string();
    let icon = icons.get(id.to_str()?, || artwork(&path));
    Some(Application {
        opener: Opener {
            name: name.strip_suffix(".app").unwrap_or(&name).to_owned().into(),
            icon,
        },
        default,
        id,
    })
}

pub(super) fn default_app(path: &Path, icons: &Icons) -> Option<Opener> {
    autoreleasepool(|_| {
        let file = NSURL::from_path(path, false, None)?;
        let app = NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&file)?;
        Some(describe(&app, true, icons)?.opener)
    })
}

pub(super) fn choices(path: &Path, _: bool, icons: &Icons) -> Vec<Application> {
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
                describe(&app, default.as_ref() == Some(&app), icons)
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

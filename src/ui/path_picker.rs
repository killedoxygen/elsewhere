//! A native prompt for one path. Cancellation leaves the caller's state alone.
use super::*;
use std::path::PathBuf;

pub(super) enum PathPicker {
    File(&'static str),
    Folder(&'static str),
}

impl PathPicker {
    pub fn open(
        self,
        cx: &mut Context<Desktop>,
        picked: impl FnOnce(&mut Desktop, Result<PathBuf, ()>, &mut Context<Desktop>) + 'static,
    ) {
        let (prompt, directories) = match self {
            Self::File(prompt) => (prompt, false),
            Self::Folder(prompt) => (prompt, true),
        };
        let selection = cx.prompt_for_paths(PathPromptOptions {
            files: !directories,
            directories,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        cx.spawn(async move |this, cx| {
            let result = selection.await;
            let _ = this.update(cx, |desktop, cx| {
                match result {
                    Ok(Ok(Some(mut paths))) => {
                        if let Some(path) = paths.pop() {
                            picked(desktop, Ok(path), cx);
                        }
                    }
                    Ok(Ok(None)) => {}
                    _ => picked(desktop, Err(()), cx),
                }
                cx.notify();
            });
        })
        .detach();
    }
}

//! A platform paste can contain only files. Let focused text fields read text,
//! and deliver a paste key to the file panes even when there is no text format.
use eframe::egui::{Event, Key, RawInput};

pub(super) fn paste_requested(event: &Event) -> bool {
    match event {
        Event::Paste(_) => true,
        Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } => {
            *key == Key::Paste
                || (modifiers.command_only() && *key == Key::V)
                || (cfg!(windows) && modifiers.shift && *key == Key::Insert)
        }
        _ => false,
    }
}

pub(super) fn translate(
    input: &mut RawInput,
    editing: bool,
    mut text: impl FnMut() -> Option<String>,
) {
    for event in &mut input.events {
        let Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } = event
        else {
            continue;
        };
        let command = modifiers.command_only();
        let windows = cfg!(windows);
        if *key == Key::Copy
            || (command && *key == Key::C)
            || (windows && modifiers.ctrl && *key == Key::Insert)
        {
            *event = Event::Copy;
        } else if *key == Key::Cut
            || (command && *key == Key::X)
            || (windows && modifiers.shift && *key == Key::Delete)
        {
            *event = Event::Cut;
        } else if editing
            && paste_requested(event)
            && let Some(value) = text()
        {
            *event = Event::Paste(value.replace("\r\n", "\n"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::Modifiers;

    fn chord(key: Key) -> RawInput {
        RawInput {
            events: vec![Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers::COMMAND,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn file_paste_does_not_depend_on_clipboard_text() {
        let mut files = chord(Key::V);
        translate(&mut files, false, || {
            panic!("file paste must preserve native formats")
        });
        assert!(paste_requested(&files.events[0]));
        let mut field = chord(Key::V);
        translate(&mut field, true, || Some("studio:~/project".into()));
        assert_eq!(field.events[0], Event::Paste("studio:~/project".into()));
        let mut copy = chord(Key::C);
        translate(&mut copy, true, || None);
        assert_eq!(copy.events[0], Event::Copy);
    }
}

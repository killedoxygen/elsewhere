//! Editing a preference is local to its row. Only a valid, confirmed value
//! reaches the model. Escape leaves the previous value in effect.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Value {
    Files,
    Bandwidth,
    Editor,
}

pub(super) struct Draft {
    pub value: Value,
    pub text: String,
    pub error: Option<String>,
}

impl Draft {
    pub fn new(value: Value, app: &Model) -> Self {
        let text = match value {
            Value::Files => app.preferences.max_files.to_string(),
            Value::Bandwidth => app.preferences.bandwidth_kib.to_string(),
            Value::Editor => app.book.editor.clone().unwrap_or_default(),
        };
        Self {
            value,
            text,
            error: None,
        }
    }

    fn save(&self, d: &mut Desktop) -> Result<(), String> {
        let text = self.text.trim();
        match self.value {
            Value::Files => {
                let max = engine::transfer::MAX_PENDING_FILES;
                let n = text
                    .parse::<usize>()
                    .ok()
                    .filter(|n| *n <= max)
                    .ok_or_else(|| format!("Enter a whole number from 0 to {max}"))?;
                d.app.limit_files(n);
            }
            Value::Bandwidth => {
                let n = text
                    .parse::<u64>()
                    .map_err(|_| "Enter a whole number or 0 for no limit")?;
                d.app.limit(n);
            }
            Value::Editor => d.apply(Action::SetEditor(text.to_owned())),
        }
        Ok(())
    }
}

pub(super) struct Description {
    pub name: &'static str,
    pub hint: &'static str,
    guide: &'static str,
}

impl Value {
    pub fn description(self) -> Description {
        match self {
            Self::Files => Description {
                name: "Files at once",
                hint: "Files at once",
                guide: "Enter 0 to choose automatically",
            },
            Self::Bandwidth => Description {
                name: "Bandwidth limit",
                hint: "KiB/s",
                guide: "KiB/s across new transfers. Enter 0 for no limit",
            },
            Self::Editor => Description {
                name: "Text editor",
                hint: "System default",
                guide: "Enter an app path or command, or leave blank for the system default",
            },
        }
    }

    pub fn display(self, app: &Model) -> String {
        match self {
            Self::Files if app.preferences.max_files == 0 => "Automatic".into(),
            Self::Files => app.preferences.max_files.to_string(),
            Self::Bandwidth if app.preferences.bandwidth_kib == 0 => "Unlimited".into(),
            Self::Bandwidth => format!("{} KiB/s", app.preferences.bandwidth_kib),
            Self::Editor => app
                .book
                .editor
                .clone()
                .unwrap_or_else(|| "System default".into()),
        }
    }
}

impl Desktop {
    pub(super) fn save_setting(&mut self) {
        let Some(mut draft) = self.settings.as_mut().and_then(|p| p.draft.take()) else {
            return;
        };
        if let Err(message) = draft.save(self) {
            draft.error = Some(message);
            self.show_setting(draft.value.description().name);
            self.settings.as_mut().unwrap().draft = Some(draft);
        }
    }

    pub(super) fn setting_editor(&self, draft: &Draft, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let description = draft.value.description();
        let tone = if draft.error.is_some() {
            p.danger
        } else {
            p.focus
        };
        col()
            .gap(px(5.))
            .py(px(6.))
            .px(px(ROW_INSET))
            .child(label(description.name))
            .child(
                row()
                    .gap(px(5.))
                    .child(
                        kit::ring(kit::address(p).h(px(30.)).flex_1(), tone).child(self.editor(
                            Field::Preference,
                            &draft.text,
                            description.hint,
                        )),
                    )
                    .child(
                        control(Icon::Close, p)
                            .tap("cancel-edit", cx, |d: &mut Self| {
                                if let Some(page) = &mut d.settings {
                                    page.draft = None
                                }
                            })
                            .button_label("Cancel edit")
                            .tooltip(hint("Cancel", p)),
                    )
                    .child(
                        primary("Save", p)
                            .tap("save-edit", cx, Self::save_setting)
                            .button_label("Save"),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .text_color(if draft.error.is_some() {
                        p.danger
                    } else {
                        p.ink_2
                    })
                    .child(
                        draft
                            .error
                            .clone()
                            .unwrap_or_else(|| description.guide.to_owned()),
                    ),
            )
    }
}

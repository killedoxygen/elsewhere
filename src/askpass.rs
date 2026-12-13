//! An OpenSSH askpass helper. Runs only as a separate child of ssh, never
//! routes prompt replies through the main window, preferences, or logs.
use eframe::egui::{self, Button, Key, RichText, vec2};
use std::io::Write;

struct Prompt {
    prompt: String,
    confirm: bool,
    answer: String,
    focus: bool,
    icon: egui::TextureHandle,
}

impl eframe::App for Prompt {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        let mut accept = false;
        let mut cancel = ui.input(|i| i.key_pressed(Key::Escape));
        egui::Frame::NONE
            .inner_margin(16)
            .fill(ui.visuals().window_fill)
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.spacing_mut().item_spacing.y = 10.0;
                let heading = if self.confirm {
                    "Confirm SSH connection"
                } else {
                    "SSH authentication"
                };
                ui.horizontal(|ui| {
                    ui.image((self.icon.id(), vec2(24., 24.)));
                    ui.label(RichText::new(heading).strong().size(15.));
                });
                let reserved = if self.confirm { 42. } else { 86. };
                egui::ScrollArea::vertical()
                    .max_height((ui.available_height() - reserved).max(28.))
                    .show(ui, |ui| {
                        ui.label(&self.prompt);
                    });
                if !self.confirm {
                    let response = ui.add(
                        egui::TextEdit::singleline(&mut self.answer)
                            .password(true)
                            .desired_width(f32::INFINITY)
                            .margin(8),
                    );
                    if self.focus {
                        response.request_focus();
                        self.focus = false;
                    }
                    accept = response.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                }
                ui.add_space((ui.available_height() - 32.).max(0.));
                let fill = ui.visuals().text_color();
                let stroke = ui.visuals().window_stroke;
                let bg = ui.visuals().window_fill;
                let submit = if self.confirm { "Confirm" } else { "Continue" };
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                    accept |= ui
                        .add_sized(
                            [98., 32.],
                            Button::new(RichText::new(submit).color(bg))
                                .fill(fill)
                                .stroke(egui::Stroke::NONE)
                                .corner_radius(8),
                        )
                        .clicked();
                    cancel |= ui
                        .add_sized(
                            [90., 32.],
                            Button::new("Cancel")
                                .fill(bg)
                                .stroke(stroke)
                                .corner_radius(8),
                        )
                        .clicked();
                });
            });
        if cancel {
            std::process::exit(1);
        }
        if accept {
            let reply = if self.confirm {
                "yes"
            } else {
                self.answer.as_str()
            };
            let mut out = std::io::stdout().lock();
            let written = writeln!(out, "{reply}").and_then(|_| out.flush());
            std::process::exit(if written.is_ok() { 0 } else { 1 });
        }
    }
}

pub fn run() -> ! {
    let prompt = std::env::args_os()
        .nth(1)
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let confirm = std::env::var("SSH_ASKPASS_PROMPT").is_ok_and(|s| s == "confirm")
        || prompt.contains("(yes/no");
    let rows = prompt
        .lines()
        .map(|s| s.chars().count().div_ceil(54).max(1))
        .sum::<usize>();
    let height = (if confirm { 112. } else { 154. }) + 18. * rows.clamp(1, 9) as f32;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(crate::app_icon())
            .with_inner_size([510., height])
            .with_min_inner_size([400., if confirm { 130. } else { 172. }]),
        centered: true,
        ..Default::default()
    };
    let _ = eframe::run_native(
        "Elsewhere — OpenSSH",
        options,
        Box::new(move |cc| {
            crate::ui::install(&cc.egui_ctx);
            let icon = crate::app_icon();
            let pixels = egui::ColorImage::from_rgba_unmultiplied(
                [icon.width as usize, icon.height as usize],
                &icon.rgba,
            );
            Ok(Box::new(Prompt {
                icon: cc
                    .egui_ctx
                    .load_texture("Elsewhere", pixels, egui::TextureOptions::LINEAR),
                prompt,
                confirm,
                answer: String::new(),
                focus: true,
            }))
        }),
    );
    std::process::exit(1)
}

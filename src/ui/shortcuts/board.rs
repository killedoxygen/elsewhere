//! A straight-on version of the landing page keyboard. Each row has fifteen
//! units. The function row and separate arrows keep every shortcut visible.
use super::*;
use kit::{mix, motion::switch};

const ROWS: &[&str] = &[
    "Esc F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12 Del",
    "` 1 2 3 4 5 6 7 8 9 0 - = ⌫",
    "Tab Q W E R T Y U I O P [ ] \\",
    "Caps A S D F G H J K L ; ' ↵",
    "⇧ Z X C V B N M , . / Shift ↑",
    if cfg!(target_os = "macos") {
        "Fn ctrl Alt Ctrl Space Cmd Option ← ↓ →"
    } else {
        "Ctrl Fn Alt Space AltGr ctrl ← ↓ →"
    },
];

fn units(key: &str) -> f32 {
    match key {
        "Esc" | "Del" | "Tab" | "\\" | "Shift" => 1.5,
        "⌫" => 2.,
        "Caps" => 1.75,
        "↵" => 2.25,
        "⇧" => 2.5,
        "Ctrl" | "ctrl" | "Cmd" | "Alt" | "Option" | "AltGr" => 1.25,
        "Space" if cfg!(target_os = "macos") => 4.75,
        "Space" => 6.,
        _ => 1.,
    }
}

fn legend(key: &str) -> &str {
    match key {
        "Ctrl" | "Cmd" if cfg!(target_os = "macos") => "⌘",
        "Alt" | "Option" if cfg!(target_os = "macos") => "⌥",
        "Shift" => "⇧",
        "Space" => "",
        "ctrl" => "Ctrl",
        k => k,
    }
}

fn shade(y: f32, blur: f32, color: Rgba, a: f32) -> BoxShadow {
    BoxShadow::new(px(0.), px(y), Rgba { a, ..color }.into()).blur_radius(px(blur))
}

pub(super) fn keyboard(
    width: f32,
    keys: &str,
    p: Palette,
    record: Option<&Context<Desktop>>,
) -> Div {
    let edge = (width * 0.013).round();
    let unit = (width - 2. * edge) / 15.;
    let gap = (unit * 0.09).round();
    let case = if p.dark { rgb(0x191718) } else { rgb(0xd4cfce) };
    let face = if p.dark { rgb(0x332f31) } else { rgb(0xfaf8f7) };
    let mut deck = col()
        .flex_none()
        .w(px(width))
        .p(px(edge))
        .rounded(px(unit * 0.38))
        .bg(case)
        .shadow(vec![
            shade(1., 0., p.ink, 0.17).inset(),
            shade(3., 0., rgb(0), if p.dark { 0.5 } else { 0.22 }),
            shade(9., 16., rgb(0), if p.dark { 0.24 } else { 0.09 }),
        ]);
    for (i, names) in ROWS.iter().enumerate() {
        let height = (unit * if i == 0 { 0.74 } else { 1. }).round();
        let mut line = row().h(px(height)).flex_none();
        let mut x = 0_f32;
        for (j, key) in names.split_whitespace().enumerate() {
            let w = ((x + units(key)) * unit).round() - (x * unit).round();
            x += units(key);
            let down = keys.split_whitespace().any(|k| k == key);
            let name = legend(key);
            let small = name.len() > 1 && name.is_ascii();
            let font = (unit * if small { 0.29 } else { 0.36 })
                .round()
                .max(if small { 8. } else { 9. });
            let cap = row()
                .justify_center()
                .flex_none()
                .w(px(w - gap))
                .h(px(height - gap - 1.))
                .relative()
                .text_size(px(font))
                .line_height(px(font + 1.))
                .font_weight(FontWeight::MEDIUM)
                .rounded(px(unit * 0.17))
                .child(name.to_owned())
                .with_spring(("cap", i * 16 + j), switch(down), move |s, t| {
                    let c = mix(face, p.there, t);
                    s.top(px(1.5 * t))
                        .text_color(mix(p.ink_2, p.on_there, t))
                        .bg(linear_gradient(
                            165.,
                            linear_color_stop(mix(c, rgb(0xffffff), 0.055 + 0.19 * t), 0.),
                            linear_color_stop(mix(c, rgb(0), 0.06), 1.),
                        ))
                        .shadow(vec![
                            shade(1., 0., rgb(0xffffff), 0.13 + 0.28 * t).inset(),
                            shade(2. - t, 0., rgb(0), if p.dark { 0.55 } else { 0.21 }),
                            shade(2., 3., rgb(0), if p.dark { 0.48 } else { 0.09 }),
                        ])
                });
            let button = row().w(px(w)).flex_none().justify_center().child(cap);
            line = if let Some(cx) = record.filter(|_| {
                !matches!(key, "Caps" | "Fn" | "AltGr" | "Esc")
                    && !(cfg!(target_os = "macos") && key == "ctrl")
            }) {
                line.child(
                    button
                        .hover(|s| s.opacity(0.82))
                        .tap(("record-cap", i * 16 + j), cx, move |d| {
                            d.browser().tap_key(key)
                        })
                        .role(Role::Button)
                        .aria_label(display(key)),
                )
            } else {
                line.child(button)
            };
        }
        debug_assert_eq!(x, 15.);
        deck = deck.child(line);
    }
    deck
}

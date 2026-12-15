//! Straight-on render of the site's Keyboard.astro. The exporter measures
//! the click regions and renders each pressed key at the same coordinates.
use super::*;
use image::imageops::crop_imm;
use kit::{image_frame, motion::switch};
use serde::Deserialize;
use std::sync::{Arc, LazyLock};

#[derive(Deserialize)]
struct Deck {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    keys: Vec<Cap>,
}

#[derive(Deserialize)]
struct Cap {
    key: String,
    left: u32,
    top: u32,
    width: u32,
    height: u32,
}

impl Cap {
    fn binding(&self) -> &str {
        match self.key.as_str() {
            "cmd" if cfg!(target_os = "macos") => "Ctrl",
            "ctrl" if !cfg!(target_os = "macos") => "Ctrl",
            "ctrl" | "cmd" | "caps" | "esc" => "",
            "alt" => "Alt",
            "fn" => "Fn",
            "shift" => "⇧",
            "enter" => "↵",
            "tab" => "Tab",
            "space" => "Space",
            "delete" => "⌫",
            "left" => "←",
            "up" => "↑",
            "right" => "→",
            key => key,
        }
    }
}

const FUNCTION: [&str; 14] = [
    "", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "Del",
];
pub(super) fn uses_functions(keys: &str) -> bool {
    keys.split_whitespace().any(|k| FUNCTION.contains(&k))
}

type Frame = Arc<RenderImage>;

struct Board {
    deck: Deck,
    base: Frame,
    size: (u32, u32),
    pressed: Vec<Frame>,
    function: Vec<(Frame, Frame)>,
}

// The four layers are the ordinary and alternate legends, each at rest and
// pressed. Keep only the sprites used on this platform after the first visit.
static BOARD: LazyLock<Board> = LazyLock::new(|| {
    let deck: Deck = serde_json::from_str(include_str!("../../../assets/keyboard/layout.json"))
        .expect("keyboard geometry");
    let atlas = image::load_from_memory(include_bytes!("../../../assets/keyboard/keys.png"))
        .expect("keyboard sprites")
        .into_rgba8();
    let height = atlas.height() / 4;
    let mut base = crop_imm(&atlas, 0, 0, atlas.width(), height).to_image();
    let mut pressed = Vec::new();
    let mut function = Vec::new();
    for (i, cap) in deck.keys.iter().enumerate() {
        let crop = |layer: u32| {
            crop_imm(
                &atlas,
                cap.left,
                cap.top + layer * height,
                cap.width,
                cap.height,
            )
        };
        let mac = cfg!(target_os = "macos") && cap.key == "cmd";
        if mac {
            image::imageops::replace(&mut base, &*crop(2), cap.left.into(), cap.top.into());
        }
        pressed.push(image_frame(crop(if mac { 3 } else { 1 }).to_image()));
        if (1..FUNCTION.len()).contains(&i) {
            function.push((
                image_frame(crop(2).to_image()),
                image_frame(crop(3).to_image()),
            ));
        }
    }
    Board {
        deck,
        size: base.dimensions(),
        base: image_frame(base),
        pressed,
        function,
    }
});

fn sprite(frame: &Frame) -> Img {
    img(frame.clone())
        .absolute()
        .size_full()
        .object_fit(ObjectFit::Fill)
}

pub(super) fn keyboard(
    width: f32,
    keys: &str,
    function_row: bool,
    record: Option<&Context<Desktop>>,
) -> Div {
    let board = &*BOARD;
    let deck = &board.deck;
    let scale = width / deck.width;
    let mut body = div()
        .relative()
        .flex_none()
        .w(px(width))
        .h(px(deck.height * scale))
        .child(
            sprite(&board.base)
                .left(px(-deck.x * scale))
                .top(px(-deck.y * scale))
                .w(px(board.size.0 as f32 * scale))
                .h(px(board.size.1 as f32 * scale)),
        );
    let mut held = keys
        .split_whitespace()
        .map(|k| if k == "↓" { "↑" } else { k })
        .collect::<Vec<_>>();
    let functions = function_row || uses_functions(keys);
    if functions {
        held.push("Fn");
    }
    for (i, cap) in deck.keys.iter().enumerate() {
        let mut button = div()
            .absolute()
            .left(px((cap.left as f32 - deck.x) * scale))
            .top(px((cap.top as f32 - deck.y) * scale))
            .w(px(cap.width as f32 * scale))
            .h(px(cap.height as f32 * scale));
        let (key, pressed) = if functions && (1..FUNCTION.len()).contains(&i) {
            let (idle, pressed) = &board.function[i - 1];
            button = button.child(sprite(idle));
            (FUNCTION[i], pressed)
        } else {
            (cap.binding(), &board.pressed[i])
        };
        // Highlight just one of each pair of modifiers.
        let down = held.iter().position(|k| *k == key);
        if let Some(j) = down {
            held.swap_remove(j);
        }
        let button = button.child(div().absolute().size_full().with_spring(
            ("cap", i),
            switch(down.is_some()),
            move |s, t| s.when(t > 0., |s| s.child(sprite(pressed)).opacity(t)),
        ));
        body = if let Some(cx) = record.filter(|_| !key.is_empty()) {
            body.child(
                button
                    .hover(|s| s.bg(rgba(0xffffff16)).rounded(px(7.)))
                    .tap(("record-cap", i), cx, move |d| d.browser().tap_key(key))
                    .role(Role::Button)
                    .aria_label(display(key)),
            )
        } else {
            body.child(button)
        };
    }
    body
}

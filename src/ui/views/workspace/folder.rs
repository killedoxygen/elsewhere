//! The server and this computer are the two folder tabs. Three slices keep
//! the corners and the shoulder round at any split, including fractional DPI.
use super::*;
use std::sync::{Arc, LazyLock};

pub(super) const LIP: f32 = 39.;
const HEIGHT: f32 = 54.;
const TAB: f32 = 212.;
const END: f32 = 22.;
const SCALE: u32 = 3;

struct Back {
    tab: Arc<RenderImage>,
    strip: Arc<RenderImage>,
    end: Arc<RenderImage>,
}

fn corner(x: f32, radius: f32) -> f32 {
    let d = (radius - x).max(0.);
    radius - (radius * radius - d * d).max(0.).sqrt()
}

impl Back {
    fn new(remote: bool) -> Self {
        let slice = |width: f32, from: f32| {
            let buffer =
                image::RgbaImage::from_fn(width as u32 * SCALE, HEIGHT as u32 * SCALE, |i, j| {
                    let x = from + (i as f32 + 0.5) / SCALE as f32;
                    let y = (j as f32 + 0.5) / SCALE as f32;
                    let t = ((x - 154.) / 52.).clamp(0., 1.);
                    let top = 31. * t * t * (3. - 2. * t) + corner(x, 13.) + corner(300. - x, 14.);
                    let d = y - top;
                    let alpha = (d * SCALE as f32 + 0.5).clamp(0., 1.);
                    let grain = ((i.wrapping_mul(47_123_451) ^ j.wrapping_mul(23_754_393))
                        .wrapping_mul(3_571_141)
                        >> 24) as f32
                        / 255.
                        - 0.5;
                    // A rolled edge, then the shadow of the front sheet. The
                    // horizontal return runs straight across all three pieces.
                    let shine = (1. - d / 1.15).clamp(0., 1.);
                    let fold = ((y - 30.) / 10.).clamp(0., 1.);
                    let relief = shine * 49. - fold * fold * 49. + grain * 10.;
                    let amount = (y / LIP).clamp(0., 1.);
                    let (top, bottom) = if remote {
                        ([255., 111., 95.], [226., 41., 60.])
                    } else {
                        ([249., 242., 222.], [208., 199., 178.])
                    };
                    let color =
                        |i: usize| (top[i] * (1. - amount) + bottom[i] * amount + relief) as u8;
                    image::Rgba([color(0), color(1), color(2), (alpha * 255.) as u8])
                });
            icons::image_frame(buffer)
        };
        Self {
            tab: slice(TAB, 0.),
            strip: slice(64., TAB),
            end: slice(END, 300. - END),
        }
    }
}

fn backing(side: Side) -> Div {
    static LOCAL: LazyLock<Back> = LazyLock::new(|| Back::new(false));
    static REMOTE: LazyLock<Back> = LazyLock::new(|| Back::new(true));
    let back = if side == Side::Local {
        &*LOCAL
    } else {
        &*REMOTE
    };
    let part =
        |image: &Arc<RenderImage>| img(image.clone()).object_fit(ObjectFit::Fill).h(px(HEIGHT));
    row()
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(HEIGHT))
        .child(part(&back.tab).w(px(TAB)).flex_none())
        .child(part(&back.strip).min_w_0().flex_1())
        .child(part(&back.end).w(px(END)).flex_none())
}

impl Desktop {
    pub(super) fn folder_tab(&self, side: Side, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let local = side == Side::Local;
        let live = !local && self.app.book.production_site(&self.app.target).is_some();
        let ink = if local { rgb(0x302a22) } else { rgb(0x390911) };
        let icon = if local {
            Icon::Laptop
        } else if live {
            Icon::Warning
        } else {
            Icon::Host
        };
        let name = if local {
            "This computer".into()
        } else if self.connected() {
            paths::host_label(&self.app.book, &self.app.target)
        } else {
            "Server".into()
        };
        let mut tab = row()
            .relative()
            .flex_none()
            .w_full()
            .h(px(LIP))
            .items_start()
            .child(backing(side));
        let handle = row()
            .h(px(36.))
            .w(px(166.))
            .pl(px(14.))
            .gap(px(7.))
            .child(glyph(icon, ink).size(px(23.)))
            .child(
                label(name.clone())
                    .text_color(ink)
                    .font_weight(STRONG)
                    .text_size(px(13.5)),
            );
        if local || self.connected() {
            let handle = handle.child(glyph(Icon::ChevronDown, ink).size(px(16.)));
            tab = tab.child(
                self.menu_button(
                    handle,
                    "endpoint",
                    if local { Menu::Places } else { Menu::Host },
                    cx,
                )
                .hover(|s| s.opacity(0.78))
                .tooltip(hint(
                    if local {
                        "Local folders".into()
                    } else {
                        self.app.target.clone()
                    },
                    p,
                )),
            );
        } else {
            tab = tab.child(handle);
        }
        let wide = self.layout.pane(side) >= 388.;
        let action = |icon, text: &'static str| {
            row()
                .h(px(26.))
                .rounded(px(6.))
                .gap(px(5.))
                .px(px(6.))
                .mr(px(2.))
                .hover(move |s| s.bg(p.hover_side))
                .child(glyph(icon, p.ink_2).size(px(19.)))
                .when(wide, |r| r.child(detail(text, p.ink_2)))
        };
        tab = tab.child(div().flex_1());
        if local {
            tab = tab.child(
                action(Icon::Open, "Open folder")
                    .id("open-local")
                    .cursor_pointer()
                    .on_click(cx.listener(|d, _, _, cx| d.browse_folder(cx)))
                    .tooltip(hint("Choose a local folder", p)),
            );
        } else if self.connected() {
            tab = tab.child(
                action(Icon::Plus, "Connect")
                    .action("connect-another", cx, Action::ChooseHost)
                    .tooltip(hint("Open another server", p)),
            );
        } else {
            tab = tab.child(
                action(Icon::Bookmark, "Saved sites")
                    .tap("sites", cx, |d| d.ask(Dialog::Sites, "")),
            );
        }
        tab
    }
}

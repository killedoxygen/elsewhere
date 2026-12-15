//! Finder handles the disk image. If the uninstalled app is opened directly,
//! the same gesture copies only this bundle, never the workspace selection.
use super::*;
use crate::model::updates::{RELEASES, Setup};
use std::sync::LazyLock;

static APP: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Png,
        include_bytes!("../../../assets/elsewhere.png").to_vec(),
    ))
});
static FOLDER: LazyLock<Arc<Image>> = LazyLock::new(|| {
    Arc::new(Image::from_bytes(
        ImageFormat::Svg,
        include_bytes!("../../../assets/applications.svg").to_vec(),
    ))
});

#[derive(Default)]
struct AppDrag(Point<Pixels>);

impl Render for AppDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .left(self.0.x - px(28.))
            .top(self.0.y - px(38.))
            .cursor(CursorStyle::ClosedHand)
            .opacity(0.83)
            .child(img(APP.clone()).size(px(56.)))
    }
}

impl Desktop {
    pub(super) fn install_sheet(&self, cx: &Context<Self>) -> Div {
        let p = self.palette;
        let Some(state) = self.app.updates.setup() else {
            return div();
        };
        let (heading, tip, action) = match state {
            Setup::Ready => (
                "Drag Elsewhere to Applications",
                "Open the installed copy from Applications to get automatic updates.",
                "Install",
            ),
            Setup::Copying => (
                "Installing Elsewhere…",
                "Copying and verifying the app.",
                "",
            ),
            Setup::Installed => (
                "Elsewhere is in Applications",
                "Quit this copy, then open Elsewhere from Applications.",
                "Open Applications",
            ),
            Setup::Exists => (
                "Elsewhere.app already exists",
                "The copy in Applications is unchanged. Open it there or replace it in Finder.",
                "Open Applications",
            ),
            Setup::Failed(reason) => ("Couldn’t install Elsewhere", reason, "Open Applications"),
            Setup::Invalid => (
                "Couldn’t verify the new copy",
                "Nothing was installed. Get a fresh download from the official release.",
                "View releases",
            ),
        };
        let tile = |picture: &Arc<Image>, name: &'static str| {
            col()
                .items_center()
                .justify_center()
                .w(px(110.))
                .h(px(106.))
                .rounded(px(kit::radius::FIELD))
                .gap(px(5.))
                .child(img(picture.clone()).size(px(68.)))
                .child(label(name).text_size(px(12.)))
        };
        let source =
            tile(&APP, "Elsewhere")
                .id("install-source")
                .when(state == Setup::Ready, |s| {
                    s.cursor(CursorStyle::OpenHand)
                        .hover(|s| s.bg(p.raised_hover))
                        .on_drag(AppDrag::default(), |_, offset, _, cx| {
                            cx.new(|_| AppDrag(offset))
                        })
                });
        let target =
            tile(&FOLDER, "Applications")
                .id("install-target")
                .when(state == Setup::Ready, |s| {
                    s.drag_over::<AppDrag>(move |s, _, _, _| s.bg(p.selected))
                        .on_drop(cx.listener(|d, _: &AppDrag, _, cx| {
                            d.app.install_mac_app();
                            cx.notify();
                        }))
                });
        let arrow = if state == Setup::Installed {
            Icon::Check
        } else {
            Icon::ArrowRight
        };
        let steps = col()
            .items_center()
            .gap(px(10.))
            .child(label(heading).font_weight(STRONG).text_size(px(16.)))
            .child(
                row()
                    .justify_center()
                    .gap(px(12.))
                    .child(source)
                    .child(glyph(arrow, p.ink_2).size(px(28.)))
                    .child(target),
            )
            .child(
                div()
                    .text_center()
                    .min_h(px(36.))
                    .text_color(p.ink_2)
                    .line_height(px(18.))
                    .child(tip),
            )
            .id("install-guide")
            .role(Role::Status)
            .aria_label(format!("{heading}. {tip}"))
            .overflow_y_scroll()
            .max_h(px((self.layout.height - 120.).max(60.)));
        col()
            .gap(px(12.))
            .child(steps)
            .child(if state == Setup::Copying {
                div().h(px(metric::CONTROL + 6.)).flex_none()
            } else {
                let cancel = if state == Setup::Ready {
                    "Not now"
                } else {
                    "Done"
                };
                self.footer(cancel, action, false, cx)
            })
    }

    pub(super) fn submit_install(&mut self) {
        match self.app.updates.setup() {
            Some(Setup::Ready) => self.app.install_mac_app(),
            Some(Setup::Invalid) => self.app.open_local(RELEASES.into()),
            Some(Setup::Installed | Setup::Exists | Setup::Failed(_)) => {
                self.dismiss();
                self.app.open_local("/Applications".into());
            }
            _ => {}
        }
    }
}

//! Settings and its return action share one fixed target at the shelf foot.
use super::*;

const SIZE: f32 = metric::CONTROL;
const OFFSET: f32 = SIZE + metric::INSET;
const BOTTOM: f32 = shelf::FOOT + (metric::ROW - SIZE) / 2.;
const LEFT: f32 = 24. - SIZE / 2.;
pub(in crate::ui) const CORNER_CLEARANCE: f32 = LEFT + SIZE + 4.;

impl Desktop {
    pub(super) fn settings_corner(
        &mut self,
        w: &Window,
        cx: &Context<Self>,
    ) -> Option<Stateful<Div>> {
        if self.view.shelf || self.placement.is_some() || cx.has_active_drag() {
            self.view.corner_hovered = false;
            self.motion.update_slide = Default::default();
            return None;
        }
        let p = self.palette;
        let back = self.settings.is_some();
        let update = self.update_action().filter(|_| !back);
        let ready = self.app.updates.ready();
        let available = update.is_some()
            && self.menu.is_none()
            && self.view.dialog.is_none()
            && !self.view.transfers
            && self.app.stray_login().is_none();
        let expanded = available && self.view.corner_hovered;
        if self.motion.update_slide.advance(
            self.motion.now,
            f32::from(expanded),
            motion::SLIDE,
            !available || cx.reduce_motion(),
        ) {
            w.request_animation_frame();
        }
        let slide = self.motion.update_slide.value();

        let icon = if back { Icon::ArrowLeft } else { Icon::Sliders };
        let edge = (update.is_some() && slide < 1.).then_some(Rgba {
            a: 1. - slide,
            ..p.accent_fill
        });
        let button = kit::floating_button(p, glyph(icon, p.ink_2).size(px(22.)), edge);
        let button = if back {
            button
                .tap("settings-back", cx, Self::settings_back)
                .aria_label(self.settings_back_label())
        } else {
            button
                .tap("settings", cx, Self::open_settings)
                .aria_label("Settings")
                .when_some(update, |s, _| {
                    s.aria_description(if ready {
                        "Update ready"
                    } else {
                        "Update available"
                    })
                })
        };

        // Make the whole path hoverable immediately, even for a fast pointer.
        let mut corner = row()
            .absolute()
            .bottom(px(BOTTOM))
            .left(px(LEFT))
            .w(px(if expanded { SIZE + OFFSET } else { SIZE }))
            .block_mouse_except_scroll()
            .id("settings-corner")
            .on_hover(cx.listener(|d, &over, _, cx| {
                d.view.corner_hovered = over;
                cx.notify();
            }));
        if let Some(update) = update
            && (expanded || slide > 0.)
        {
            // Only the face moves. Remove its click target as soon as the pointer leaves.
            let face = kit::floating_button(p, glyph(update.icon, p.accent).size(px(22.)), None)
                .left(px((slide - 1.) * OFFSET))
                .opacity(slide);
            let slot = div().absolute().left(px(OFFSET)).size(px(SIZE)).child(face);
            corner = if expanded {
                // A refresh arrow alone doesn't explain that this quits the app.
                corner.child(
                    update
                        .bind(slot, cx)
                        .when(ready, |s| s.hint_at(update.label, p, Anchor::RightCenter)),
                )
            } else {
                corner.child(slot)
            };
        }
        Some(corner.child(button.role(Role::Button)))
    }
}

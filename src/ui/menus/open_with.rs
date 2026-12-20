use super::*;
use std::{path::PathBuf, time::Instant};

const OPEN_DELAY: Duration = Duration::from_millis(140);
const CROSSING_DELAY: Duration = Duration::from_millis(320);
const GAP: f32 = 3.;

/// Reserve room before the submenu appears. Opening it must never move the
/// trigger or put an application under the pointer in a narrow window.
pub(super) fn fit(x: f32, width: f32, window: f32) -> (f32, f32) {
    let width = width.min(((window - 16. - GAP) / 2.).floor());
    let right = window - 8. - width;
    let x = x.clamp(8., right);
    if x < 8. + width + GAP {
        (x.min(right - width - GAP), width)
    } else {
        (x, width)
    }
}

impl apps::Chooser {
    pub(super) fn bounds(&self) -> Bounds<Pixels> {
        self.navigation.scroll.bounds().dilate(px(metric::INSET))
    }

    fn trigger(&self, parent: &ScrollHandle) -> Bounds<Pixels> {
        let row = parent.bounds_for_item(self.row).unwrap_or_default() + parent.offset();
        row.intersect(&parent.bounds())
    }
}

/// The pointer can cross other commands on its way from the trigger to either
/// corner of the submenu's near edge. Use its actual placement, including flips.
fn aiming(from: Point<Pixels>, at: Point<Pixels>, menu: Bounds<Pixels>) -> bool {
    let edge = from.x.clamp(menu.left(), menu.right());
    if edge == from.x {
        return false;
    }
    let progress = (at.x - from.x) / (edge - from.x);
    if !(0.0..=1.0).contains(&progress) {
        return false;
    }
    let top = from.y + (menu.top() - from.y) * progress;
    let bottom = from.y + (menu.bottom() - from.y) * progress;
    at.y >= top - px(4.) && at.y <= bottom + px(4.)
}

impl Desktop {
    pub(super) fn open_with_item(&self, m: &mut MenuList, file: PathBuf) {
        let index = m.commands.len();
        let row = m.rows;
        m.submenu = Some(index);
        let item = m
            .item(Icon::Stepper, "Open with…")
            .trail(glyph(Icon::ChevronRight, m.p.ink_2))
            .current(m.submenu_open);
        let name = item.title().clone();
        let trigger = m.command_row(
            name.clone(),
            None,
            |active| item.raised().current(active).into_row(),
            move |d, w, cx| {
                d.apps.hover = None;
                if d.apps.chooser.is_none() {
                    d.navigation.select(index, name.clone(), row);
                    d.find_apps(file.clone(), row, false, w, cx);
                }
            },
        );
        let open = m.commands[index].run.clone();
        let hover = m.cx.listener(move |d, &over: &bool, w, cx| {
            if !over || d.apps.chooser.is_some() {
                d.apps.hover = None;
                return;
            }
            let open = open.clone();
            d.apps.hover = Some(cx.spawn_in(w, async move |this, cx| {
                cx.background_executor().timer(OPEN_DELAY).await;
                let _ = this.update_in(cx, |d, w, cx| {
                    open(d, w, cx);
                    cx.notify();
                });
            }));
        });
        m.push(trigger.aria_expanded(m.submenu_open).on_hover(hover));
    }

    pub(in crate::ui) fn update_chooser(&mut self, cx: &Context<Self>) {
        if !matches!(self.menu, Some((Menu::File(..), _))) {
            self.apps.close_menu();
        } else if let Some(chooser) = &self.apps.chooser {
            if chooser.trigger(&self.navigation.scroll).is_empty() {
                self.close_chooser();
            } else if let Some(deadline) = chooser.close_at {
                if deadline <= self.motion.now {
                    self.close_chooser();
                } else {
                    self.wake.within(deadline - self.motion.now, cx);
                }
            }
        }
    }

    pub(super) fn close_chooser(&mut self) {
        self.apps.close_menu();
        self.navigation.clear_selection();
    }

    pub(super) fn aim_at_apps(
        &mut self,
        e: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(chooser) = &mut self.apps.chooser else {
            return;
        };
        let at = e.position;
        let menu = chooser.bounds();
        let row = chooser.trigger(&self.navigation.scroll);
        if menu.contains(&at) {
            chooser.apex = None;
        } else if row.contains(&at) {
            chooser.apex = Some(at);
        } else if chooser.apex.is_some_and(|from| aiming(from, at, menu))
            || (row.top()..row.bottom()).contains(&at.y)
                && menu.dilate(px(GAP + metric::INSET)).contains(&at)
        {
            // Don't leave the submenu stuck open if the pointer stops en route.
            chooser.close_at = Some(Instant::now() + CROSSING_DELAY);
            self.wake.within(CROSSING_DELAY, cx);
            return;
        } else {
            self.close_chooser();
            cx.notify();
            return;
        }
        chooser.close_at = None;
    }

    pub(super) fn applications_popup(
        &self,
        chooser: &apps::Chooser,
        width: f32,
        cx: &Context<Self>,
    ) -> Anchored {
        let items = self.application_items(chooser, cx);
        let inset = px(metric::INSET);
        let popup = surface(self.palette, kit::Layer::Popover)
            .p(inset)
            .w(px(width))
            .on_mouse_move(cx.listener(Self::aim_at_apps))
            .child(
                items
                    .list
                    .id("open-with-items")
                    .role(Role::Menu)
                    .aria_label("Open with")
                    .track_scroll(&chooser.navigation.scroll)
                    .max_h(px(self.layout.height - 16.) - inset * 2.)
                    .overflow_y_scroll(),
            );
        anchored()
            .attach(chooser.trigger(&self.navigation.scroll), Anchor::TopRight)
            .offset(point(inset + px(GAP), -inset))
            .snap_to_window_with_margin(px(8.))
            .child(popup)
    }

    pub(super) fn application_items<'a, 'b>(
        &'a self,
        menu: &apps::Chooser,
        cx: &'a Context<'b, Self>,
    ) -> MenuList<'a, 'b> {
        let mut m = MenuList::new(
            cx,
            self.palette,
            &menu.navigation,
            &self.app.preferences.shortcuts,
        );
        self.applications_menu(menu, &mut m);
        m
    }

    fn applications_menu(&self, menu: &apps::Chooser, m: &mut MenuList) {
        let path = &menu.path;
        let Some(apps) = &menu.apps else {
            return m.say("Finding applications…");
        };
        if apps.is_empty() {
            m.say("No suggested applications.");
        }
        for app in apps {
            let file = path.clone();
            let id = app.id.clone();
            let mut item = kit::line(m.p).name(app.name.clone());
            if app.default {
                item = item.trail(caption("Default", m.p));
            }
            m.add(item, move |d| {
                let id = id.clone();
                d.app
                    .open_using(file.clone(), move |file| apps::launch(file, &id));
            });
        }
        if menu.all {
            return;
        }
        let file = path.clone();
        m.gap();
        let more = kit::line(m.p).name("Other applications…");
        #[cfg(windows)]
        m.add(more, move |d| d.app.open_using(file.clone(), apps::choose));
        #[cfg(target_os = "linux")]
        {
            let row = menu.row;
            m.command(more, None, move |d, w, cx| {
                d.find_apps(file.clone(), row, true, w, cx);
            });
        }
        #[cfg(target_os = "macos")]
        m.command(more, None, move |d, _, cx| {
            d.menu = None;
            let file = file.clone();
            PathPicker::File("Choose an application").open(cx, move |d, picked, _| match picked {
                Ok(app) => d.app.open_using(file, move |file| apps::launch(file, &app)),
                Err(()) => d.app.notice("Couldn’t open the application picker."),
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{GAP, aiming, fit};
    use gpui::{Bounds, point, px, size};

    #[test]
    fn diagonals_reach_either_side_even_when_the_menu_shifts_up() {
        let start = point(px(300.), px(200.));
        for direction in [-1.0_f32, 1.] {
            let at = |dx, dy| start + point(px(direction * dx), px(dy));
            let left = if direction < 0. { 0. } else { 400. };
            let menu = Bounds::new(point(px(left), px(60.)), size(px(200.), px(200.)));
            assert!(aiming(start, at(50., -65.), menu));
            assert!(aiming(start, at(50., 28.), menu));
            assert!(!aiming(start, at(50., -90.), menu));
            assert!(!aiming(start, at(50., 50.), menu));
            assert!(!aiming(start, at(0., 20.), menu));
            assert!(!aiming(start, at(-20., 0.), menu));
        }
    }

    #[test]
    fn the_trigger_and_apps_fit_side_by_side_at_any_click_position() {
        for window in [400., 540., 660., 1240.] {
            for x in [-12., 20., window * 0.5, window - 12.] {
                let (left, width) = fit(x, 262., window);
                let right = window - left - width;
                assert!(left >= 8. && right >= 8.);
                assert!(left.max(right) >= width + GAP + 8.);
            }
        }
    }
}

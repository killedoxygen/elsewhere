//! Drawing again after a while, for what changes with nothing happening: a fill moving
//! on, a typed name fading, an offer running out.
use super::Desktop;
use gpui::{Context, Task};
use std::time::{Duration, Instant};

/// The one pending redraw. Whatever needs the window drawn again later asks here each
/// frame, and a moment that is already covered starts nothing new.
#[derive(Default)]
pub(super) struct Wake {
    due: Option<Instant>,
    task: Option<Task<()>>,
}

impl Wake {
    /// Draw again no later than `delay` from now.
    pub fn within(&mut self, delay: Duration, cx: &Context<Desktop>) {
        let now = Instant::now();
        let due = now + delay;
        if self.due.is_some_and(|set| set > now && set <= due) {
            return;
        }
        self.due = Some(due);
        // Replacing the task drops the later one it stood in for.
        self.task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            let _ = this.update(cx, |this, cx| {
                this.wake.due = None;
                cx.notify()
            });
        }));
    }
}

//! The kit's primitives, plus the one thing only this window can do: apply an action.
use super::{Desktop, actions::Action};
use gpui::{prelude::*, *};
pub use kit::*;

pub trait Act {
    fn action(
        self,
        id: impl Into<ElementId>,
        cx: &Context<Desktop>,
        action: Action,
    ) -> Stateful<Div>;
}

impl Act for Div {
    fn action(
        self,
        id: impl Into<ElementId>,
        cx: &Context<Desktop>,
        action: Action,
    ) -> Stateful<Div> {
        self.tap(id, cx, move |this: &mut Desktop| {
            this.app.apply(action.clone())
        })
    }
}

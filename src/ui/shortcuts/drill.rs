//! A round asks for each command once, in random order.
//! Misses, hints and skips all become candidates for a focused retry.
use super::{Bindings, Command};

pub(super) struct Drill {
    pub(super) total: usize,
    pub(super) correct: Option<Command>,
    pub(super) remaining: Vec<Command>,
    pub(super) missed: Vec<Command>,
    pub(super) hint: bool,
    pub(super) wrong: bool,
}

impl Drill {
    pub(super) fn new(commands: &[Command]) -> Self {
        let mut remaining = commands.to_vec();
        fastrand::shuffle(&mut remaining);
        Self {
            total: remaining.len(),
            correct: None,
            remaining,
            missed: vec![],
            hint: false,
            wrong: false,
        }
    }

    pub(super) fn target(&self) -> Option<Command> {
        self.remaining.last().copied()
    }

    pub(super) fn answer(&mut self, keys: &str, bindings: &Bindings) {
        let Some(cmd) = self.target() else { return };
        if bindings.keys(cmd) == keys {
            self.correct = self.remaining.pop();
            self.hint = false;
            self.wrong = false;
        } else {
            self.wrong = true;
            self.reveal();
        }
    }

    pub(super) fn skip(&mut self) {
        self.reveal();
        self.remaining.pop();
        self.wrong = false;
        self.hint = false;
    }

    pub(super) fn reveal(&mut self) {
        self.correct = None;
        self.hint = true;
        if let Some(cmd) = self.target()
            && !self.missed.contains(&cmd)
        {
            self.missed.push(cmd);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Command::{Delete, Send};

    #[test]
    fn only_a_current_binding_advances_and_misses_count_once() {
        let mut keys = Bindings::default();
        keys.set(Send, "Ctrl U").unwrap();
        let mut round = Drill::new(&[Send]);
        round.answer("Ctrl ↵", &keys);
        round.reveal();
        assert_eq!(round.target(), Some(Send));
        assert_eq!(round.missed, [Send]);
        round.answer("Ctrl U", &keys);
        assert!(round.target().is_none());
        let mut skip = Drill::new(&[Delete]);
        skip.skip();
        assert!(skip.target().is_none());
        assert_eq!(skip.missed, [Delete]);
    }
}

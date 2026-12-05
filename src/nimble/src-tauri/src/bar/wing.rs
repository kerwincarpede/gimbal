#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::time::Duration;

use serde::Serialize;

pub(super) const FOLD_CAP: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Presentation {
    pub id: u64,
    pub appeared: bool,
}

#[derive(Default)]
pub(super) struct Fold(Option<u64>);

impl Fold {
    pub fn start(&mut self, presentation: u64) -> Duration {
        self.0 = Some(presentation);
        FOLD_CAP
    }

    pub fn pending(&self) -> bool {
        self.0.is_some()
    }

    pub fn cancel(&mut self) -> bool {
        self.0.take().is_some()
    }

    pub fn finish(&mut self, presentation: u64) -> bool {
        self.0 == Some(presentation) && self.cancel()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fold_can_finish_early_but_waits_no_more_than_three_hundred_milliseconds() {
        let mut fold = Fold::default();
        assert_eq!(fold.start(1), Duration::from_millis(300));
        assert!(fold.pending());
        assert!(fold.finish(1));
        assert!(!fold.finish(1));
        assert!(!fold.pending());
    }

    #[test]
    fn a_returning_bar_ignores_an_old_fold_reply_or_timeout() {
        let mut fold = Fold::default();
        fold.start(1);
        assert!(fold.cancel());
        fold.start(2);
        assert!(!fold.finish(1));
        assert!(fold.finish(2));
    }
}

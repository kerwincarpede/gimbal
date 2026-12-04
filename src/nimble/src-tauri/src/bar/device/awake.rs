//! Owns the display-sleep assertion independently of the bar's visibility.

pub(super) trait Assertion {
    fn release(&mut self) -> Result<(), AwakeError>;
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum AwakeError {
    Acquire(i32),
    Release(i32),
    Quitting,
}

impl std::fmt::Display for AwakeError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Acquire(code) => {
                write!(formatter, "Could not keep the display awake ({code:#x}).")
            }
            Self::Release(code) => {
                write!(formatter, "Could not let the display sleep ({code:#x}).")
            }
            Self::Quitting => formatter.write_str("Nimble is quitting."),
        }
    }
}

pub(super) struct Awake<A> {
    held: Option<(A, u64)>,
    quitting: bool,
}

impl<A: Assertion> Default for Awake<A> {
    fn default() -> Self {
        Self {
            held: None,
            quitting: false,
        }
    }
}

impl<A: Assertion> Awake<A> {
    pub(super) fn since_ms(&self) -> Option<u64> {
        self.held.as_ref().map(|(_, since_ms)| *since_ms)
    }

    pub(super) fn toggle(
        &mut self,
        now_ms: u64,
        acquire: impl FnOnce() -> Result<A, AwakeError>,
    ) -> Result<(), AwakeError> {
        if self.quitting {
            return Err(AwakeError::Quitting);
        }
        if self.held.is_some() {
            return self.stop();
        }
        self.held = Some((acquire()?, now_ms));
        Ok(())
    }

    pub(super) fn stop(&mut self) -> Result<(), AwakeError> {
        if let Some((assertion, _)) = &mut self.held {
            // Keep the handle and its original start time if release fails.
            assertion.release()?;
            self.held = None;
        }
        Ok(())
    }

    pub(super) fn shutdown(&mut self) -> Result<(), AwakeError> {
        self.quitting = true;
        self.stop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Default)]
    struct FakePower {
        acquired: Cell<u32>,
        released: Cell<u32>,
        fail_release: Cell<bool>,
    }

    struct FakeAssertion<'a>(&'a FakePower);

    impl FakePower {
        fn acquire(&self) -> Result<FakeAssertion<'_>, AwakeError> {
            self.acquired.set(self.acquired.get() + 1);
            Ok(FakeAssertion(self))
        }
    }

    impl Assertion for FakeAssertion<'_> {
        fn release(&mut self) -> Result<(), AwakeError> {
            if self.0.fail_release.get() {
                return Err(AwakeError::Release(2));
            }
            self.0.released.set(self.0.released.get() + 1);
            Ok(())
        }
    }

    #[test]
    fn toggles_and_releases_on_stop_or_quit() {
        let power = FakePower::default();
        let mut awake = Awake::default();
        assert_eq!(awake.since_ms(), None);
        assert_eq!(awake.stop(), Ok(()));

        assert_eq!(awake.toggle(123, || power.acquire()), Ok(()));
        assert_eq!(awake.since_ms(), Some(123));
        assert_eq!(awake.toggle(234, || unreachable!()), Ok(()));
        assert_eq!(awake.since_ms(), None);

        assert_eq!(awake.toggle(345, || power.acquire()), Ok(()));
        assert_eq!(awake.stop(), Ok(()));
        assert_eq!(awake.stop(), Ok(()));
        assert_eq!(awake.since_ms(), None);

        assert_eq!(awake.toggle(456, || power.acquire()), Ok(()));
        assert_eq!(awake.shutdown(), Ok(()));
        assert_eq!(awake.since_ms(), None);
        assert_eq!(
            awake.toggle(567, || unreachable!()),
            Err(AwakeError::Quitting)
        );
        assert_eq!(power.acquired.get(), 3);
        assert_eq!(power.released.get(), 3);
    }

    #[test]
    fn a_failed_native_call_does_not_change_the_shown_state() {
        let power = FakePower::default();
        let mut awake = Awake::default();
        assert_eq!(
            awake.toggle(123, || Err(AwakeError::Acquire(1))),
            Err(AwakeError::Acquire(1))
        );
        assert_eq!(awake.since_ms(), None);

        assert_eq!(awake.toggle(234, || power.acquire()), Ok(()));
        power.fail_release.set(true);
        assert_eq!(awake.stop(), Err(AwakeError::Release(2)));
        assert_eq!(awake.since_ms(), Some(234));
        power.fail_release.set(false);
        assert_eq!(awake.stop(), Ok(()));
        assert_eq!(awake.since_ms(), None);
        assert_eq!(power.released.get(), 1);
    }
}

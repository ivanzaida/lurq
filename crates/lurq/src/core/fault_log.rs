//! A fault that repeats is said in the log once.
//!
//! A renderer that cannot draw fails in every frame, and a list with a hole in it has the hole in every layout:
//! said each time at WARN or ERROR, one fault is some hundred lines a second in the app's log, and what else
//! went wrong is lost among them. The first line of such a run is written at the fault's own level, and those
//! after it at DEBUG, until the fault is gone and comes again.
//!
//! What is no fault (a list given other items, a future that ended) is said at DEBUG from the start.

use std::{
  hash::{Hash, Hasher},
  sync::atomic::{AtomicU64, Ordering},
};

/// Writes a line of the log at `$level` where `$first` holds, and at DEBUG where it does not: `$first` is whether
/// the fault begins a run ([`FaultRun::begins`], or what the place keeps of it itself).
macro_rules! say_fault {
  ($first:expr, $level:ident, $($line:tt)*) => {
    if $first {
      tracing::$level!($($line)*);
    } else {
      tracing::debug!($($line)*);
    }
  };
}

pub(crate) use say_fault;

/// What one place in the code said last of its fault, for [`say_fault`]. A place that learns the fault is gone
/// (a frame drawn after those that failed) says so with [`Self::ended`]; one that never learns it leaves the
/// run open, and the same fault is at DEBUG from then on while another one is said at its level.
pub(crate) struct FaultRun(AtomicU64);

/// Nothing said, or the fault is gone. No fault has it for its key.
const NONE: u64 = 0;

impl FaultRun {
  pub(crate) const fn new() -> Self {
    Self(AtomicU64::new(NONE))
  }

  /// Whether `fault` begins a run: it is not what this place said last. `fault` is what tells one fault from
  /// another there (the error's words), or `()` where there is one fault only.
  pub(crate) fn begins(&self, fault: impl Hash) -> bool {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    fault.hash(&mut hasher);
    let key = hasher.finish() | 1;
    self.0.swap(key, Ordering::Relaxed) != key
  }

  /// The fault is gone: the next one begins a run, whatever it is.
  pub(crate) fn ended(&self) {
    self.0.store(NONE, Ordering::Relaxed);
  }
}

#[cfg(test)]
mod tests {
  use super::FaultRun;

  #[test]
  fn a_fault_begins_a_run_once_until_it_ends_or_another_comes() {
    let run = FaultRun::new();
    assert!(run.begins("no device"));
    assert!(!run.begins("no device"));
    assert!(!run.begins("no device"));
    assert!(run.begins("no shader"), "another fault is said at its level");
    assert!(
      run.begins("no device"),
      "and the first one after it is a run of its own"
    );
    run.ended();
    assert!(
      run.begins("no device"),
      "a fault that comes again after it was gone is said again"
    );
    assert!(!run.begins("no device"));
  }

  #[test]
  fn a_place_with_one_fault_keys_it_by_nothing() {
    let run = FaultRun::new();
    assert!(run.begins(()));
    assert!(!run.begins(()));
    run.ended();
    assert!(run.begins(()));
  }
}

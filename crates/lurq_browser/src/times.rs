//! When a page was a person's, for what it logged then.

use std::{
  collections::VecDeque,
  time::{Duration, SystemTime},
};

/// What a person does no further apart is one time: a word typed, a drag.
const NEAR: Duration = Duration::from_millis(250);
/// Past so many the oldest two become one, so that none is forgotten.
const MOST: usize = 500;

/// From when until when; one with no end goes on.
type Time = (SystemTime, Option<SystemTime>);

#[derive(Default)]
pub(crate) struct Times {
  held: VecDeque<Time>,
  touched: VecDeque<Time>,
}

fn add(times: &mut VecDeque<Time>, time: Time) {
  times.push_back(time);
  if times.len() > MOST
    && let Some((from, _)) = times.pop_front()
    && let Some(next) = times.front_mut()
  {
    next.0 = from;
  }
}

impl Times {
  pub fn touch(&mut self, now: SystemTime) {
    if let Some((_, Some(to))) = self.touched.back_mut()
      && now.duration_since(*to).is_ok_and(|since| since < NEAR)
    {
      *to = now;
      return;
    }
    add(&mut self.touched, (now, Some(now)));
  }

  /// The page is theirs until it is let go of.
  pub fn hold(&mut self, now: SystemTime) {
    if self.held.back().is_none_or(|(_, to)| to.is_some()) {
      add(&mut self.held, (now, None));
    }
  }

  pub fn let_go(&mut self, now: SystemTime) {
    if let Some((_, to)) = self.held.back_mut() {
      to.get_or_insert(now);
    }
  }

  /// Whether it was theirs at that moment, where it stays theirs for `rest` after they did something.
  pub fn has(&self, at: SystemTime, rest: Duration) -> bool {
    let is_held = |(from, to): &Time| *from <= at && to.is_none_or(|to| at <= to);
    let is_touched = |(from, to): &Time| {
      let since = to.map(|to| at.duration_since(to).unwrap_or_default());
      *from <= at && since.is_some_and(|since| since < rest)
    };
    self.held.iter().any(is_held) || self.touched.iter().any(is_touched)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn at(ms: u64) -> SystemTime {
    SystemTime::UNIX_EPOCH + Duration::from_millis(ms)
  }

  #[test]
  fn a_page_is_theirs_while_they_hold_it_and_a_rest_after_a_touch() {
    let rest = Duration::from_secs(2);
    let mut times = Times::default();
    assert!(!times.has(at(0), rest));
    times.touch(at(1000));
    times.touch(at(1200));
    times.touch(at(9000));
    let has = |times: &Times, all: &[u64]| all.iter().map(|ms| times.has(at(*ms), rest)).collect::<Vec<_>>();
    assert_eq!(times.touched.len(), 2, "what is near is one");
    assert_eq!(
      has(&times, &[999, 1000, 3199, 3200, 8999, 9000, 11_000]),
      [false, true, true, false, false, true, false]
    );
    assert!(!times.has(at(9000), Duration::ZERO) && times.has(at(99_000), Duration::MAX));

    times.hold(at(20_000));
    times.hold(at(21_000));
    assert_eq!(has(&times, &[19_999, 20_000, 500_000]), [false, true, true]);
    times.let_go(at(22_000));
    times.let_go(at(30_000));
    assert_eq!(has(&times, &[20_500, 22_000, 22_001]), [true, true, false]);
  }

  #[test]
  fn the_oldest_times_become_one_and_none_is_forgotten() {
    let mut times = Times::default();
    let all = MOST as u64 + 10;
    (0..all).for_each(|n| times.touch(at(n * 1000)));
    assert_eq!(times.touched.len(), MOST);
    assert!((0..all).all(|n| times.has(at(n * 1000), Duration::from_millis(1))));
  }
}

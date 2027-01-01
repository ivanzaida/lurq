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

  /// Whether it was theirs at any moment from `first` to `last`, where it stays theirs for `rest` after they did
  /// something.
  pub fn has(&self, (first, last): (SystemTime, SystemTime), rest: Duration) -> bool {
    let is_held = |(from, to): &Time| *from <= last && to.is_none_or(|to| first <= to);
    let is_touched = |(from, to): &Time| {
      let since = to.map(|to| first.duration_since(to).unwrap_or_default());
      *from <= last && since.is_some_and(|since| since < rest)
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

  fn has(times: &Times, ms: u64, rest: Duration) -> bool {
    times.has((at(ms), at(ms)), rest)
  }

  #[test]
  fn a_page_is_theirs_while_they_hold_it_and_a_rest_after_a_touch() {
    let rest = Duration::from_secs(2);
    let mut times = Times::default();
    assert!(!has(&times, 0, rest));
    times.touch(at(1000));
    times.touch(at(1200));
    times.touch(at(9000));
    let had = |times: &Times, all: &[u64]| all.iter().map(|ms| has(times, *ms, rest)).collect::<Vec<_>>();
    assert_eq!(times.touched.len(), 2, "what is near is one");
    assert_eq!(
      had(&times, &[999, 1000, 3199, 3200, 8999, 9000, 11_000]),
      [false, true, true, false, false, true, false]
    );
    assert!(!has(&times, 9000, Duration::ZERO) && has(&times, 99_000, Duration::MAX));

    times.hold(at(20_000));
    times.hold(at(21_000));
    assert_eq!(had(&times, &[19_999, 20_000, 500_000]), [false, true, true]);
    times.let_go(at(22_000));
    times.let_go(at(30_000));
    assert_eq!(had(&times, &[20_500, 22_000, 22_001]), [true, true, false]);
  }

  #[test]
  fn a_time_shorter_than_what_a_moment_is_off_by_is_not_passed_over() {
    let mut times = Times::default();
    times.hold(at(1000));
    times.let_go(at(1001));
    times.touch(at(5000));
    let had = |first: u64, last: u64| times.has((at(first), at(last)), Duration::from_millis(1));
    assert!(had(998, 1003) && had(998, 1000) && had(1001, 1005));
    assert!(!had(996, 999) && !had(1002, 1006));
    assert!(had(4998, 5002) && !had(4996, 4999) && !had(5001, 5005));
  }

  #[test]
  fn the_oldest_times_become_one_and_none_is_forgotten() {
    let mut times = Times::default();
    let all = MOST as u64 + 10;
    (0..all).for_each(|n| times.touch(at(n * 1000)));
    assert_eq!(times.touched.len(), MOST);
    assert!((0..all).all(|n| has(&times, n * 1000, Duration::from_millis(1))));
  }
}

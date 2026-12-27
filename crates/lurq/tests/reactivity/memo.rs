use std::{
  sync::{Arc, Mutex, mpsc},
  thread,
  time::Duration,
};

use lurq::core::{Effect, Memo, Signal};

#[test]
fn memo_computes_initial_value() {
  let s = Signal::new(3);
  let m = Memo::new(move || s.get() * 2);
  assert_eq!(m.get(), 6);
}

#[test]
fn memo_recomputes_on_dependency_change() {
  let s = Signal::new(5);
  let sc = s.clone();
  let m = Memo::new(move || sc.get() * 10);
  assert_eq!(m.get(), 50);
  s.set(3);
  assert_eq!(m.get(), 30);
}

#[test]
fn memo_with_accesses_value() {
  let s = Signal::new(7);
  let sc = s.clone();
  let m = Memo::new(move || sc.get() + 1);
  let result = m.with(|v| *v);
  assert_eq!(result, 8);
}

#[test]
fn memo_does_not_propagate_unchanged_value() {
  let s = Signal::new(5);
  let sc = s.clone();
  let m = Memo::new(move || {
    let v = sc.get();
    if v > 10 { "big" } else { "small" }
  });
  assert_eq!(m.get(), "small");
  s.set(3);
  assert_eq!(m.get(), "small");
}

#[test]
fn memo_propagates_on_actual_change() {
  let s = Signal::new(5);
  let sc = s.clone();
  let m = Memo::new(move || {
    let v = sc.get();
    if v > 10 { "big" } else { "small" }
  });
  assert_eq!(m.get(), "small");
  s.set(20);
  assert_eq!(m.get(), "big");
}

#[test]
fn memo_clone_shares_value() {
  let s = Signal::new(1);
  let sc = s.clone();
  let m1 = Memo::new(move || sc.get() * 100);
  let m2 = m1.clone();
  assert_eq!(m2.get(), 100);
  s.set(2);
  assert_eq!(m1.get(), 200);
  assert_eq!(m2.get(), 200);
}

#[test]
fn memo_with_multiple_dependencies() {
  let a = Signal::new(2);
  let b = Signal::new(3);
  let ac = a.clone();
  let bc = b.clone();
  let m = Memo::new(move || ac.get() + bc.get());
  assert_eq!(m.get(), 5);
  a.set(10);
  assert_eq!(m.get(), 13);
  b.set(20);
  assert_eq!(m.get(), 30);
}

#[test]
fn memo_chains() {
  let s = Signal::new(1);
  let sc = s.clone();
  let m1 = Memo::new(move || sc.get() * 2);
  let m1c = m1.clone();
  let m2 = Memo::new(move || m1c.get() + 10);
  assert_eq!(m2.get(), 12);
  s.set(5);
  assert_eq!(m1.get(), 10);
  assert_eq!(m2.get(), 20);
}

#[test]
fn memo_ends_with_the_newest_values_of_two_threads() {
  const LONG: Duration = Duration::from_secs(20);
  let (one, two) = (Signal::new(0), Signal::new(0));
  let (has_read, read) = mpsc::channel();
  let (go_on, may_go_on) = mpsc::channel::<()>();
  // The first computation that finds this waits, with what it has read, until the test lets it go on.
  let slow = Arc::new(Mutex::new(None));
  let sum = Memo::new({
    let (one, two, slow) = (one.clone(), two.clone(), slow.clone());
    move || {
      let sum = one.get() + two.get();
      let waits: Option<mpsc::Receiver<()>> = slow.lock().unwrap().take();
      if let Some(waits) = waits {
        has_read.send(()).unwrap();
        waits.recv_timeout(LONG).unwrap();
      }
      sum
    }
  });
  *slow.lock().unwrap() = Some(may_go_on);

  let other = thread::spawn(move || one.set(1));
  read.recv_timeout(LONG).unwrap();
  two.set(10);
  go_on.send(()).unwrap();
  other.join().unwrap();

  assert_eq!(sum.get(), 11);
}

#[test]
fn memo_is_new_at_once_for_an_observer_that_writes_another_of_its_sources() {
  let (one, two) = (Signal::new(0), Signal::new(0));
  let sum = Memo::new({
    let (one, two) = (one.clone(), two.clone());
    move || one.get() + two.get()
  });
  let seen = Arc::new(Mutex::new(Vec::new()));
  let _effect = Effect::new({
    let seen = seen.clone();
    move || {
      if sum.get() == 1 {
        two.set(10);
        seen.lock().unwrap().push(sum.get());
      }
    }
  });

  one.set(1);

  assert_eq!(*seen.lock().unwrap(), [11]);
}

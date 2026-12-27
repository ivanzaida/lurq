use lurq::core::Signal;

#[cfg(debug_assertions)]
use crate::support::window::within;

#[test]
fn get_returns_initial_value() {
  let s = Signal::new(42);
  assert_eq!(s.get(), 42);
}

#[test]
fn set_updates_value() {
  let s = Signal::new(0);
  s.set(99);
  assert_eq!(s.get(), 99);
}

#[test]
fn update_mutates_in_place() {
  let s = Signal::new(10);
  s.update(|v| *v += 5);
  assert_eq!(s.get(), 15);
}

#[test]
fn with_reads_without_cloning() {
  let s = Signal::new(vec![1, 2, 3]);
  let len = s.with(|v| v.len());
  assert_eq!(len, 3);
}

#[test]
fn get_untracked_returns_value() {
  let s = Signal::new(7);
  assert_eq!(s.get_untracked(), 7);
}

#[test]
fn clone_shares_state() {
  let s1 = Signal::new(0);
  let s2 = s1.clone();
  s1.set(42);
  assert_eq!(s2.get(), 42);
}

#[test]
fn from_creates_signal() {
  let s: Signal<i32> = 123.into();
  assert_eq!(s.get(), 123);
}

#[test]
fn multiple_sets_keep_last() {
  let s = Signal::new(0);
  s.set(1);
  s.set(2);
  s.set(3);
  assert_eq!(s.get(), 3);
}

#[test]
fn signal_with_string() {
  let s = Signal::new("hello".to_owned());
  s.update(|v| v.push_str(" world"));
  assert_eq!(s.get(), "hello world");
}

#[test]
fn signal_with_vec() {
  let s = Signal::new(vec![1]);
  s.update(|v| v.push(2));
  s.update(|v| v.push(3));
  assert_eq!(s.get(), vec![1, 2, 3]);
}

#[test]
fn with_untracked_reads() {
  let s = Signal::new(42);
  let v = s.with_untracked(|v| *v);
  assert_eq!(v, 42);
}

#[test]
fn update_complex_struct() {
  #[derive(Clone, Debug, PartialEq, lurq::DevtoolsInspectable)]
  struct State {
    x: i32,
    y: String,
  }
  let s = Signal::new(State { x: 0, y: "a".into() });
  s.update(|s| {
    s.x = 10;
    s.y = "b".into();
  });
  let val = s.get();
  assert_eq!(val.x, 10);
  assert_eq!(val.y, "b");
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "was written inside its own `with`")]
fn set_inside_its_own_with_panics() {
  within(20, || {
    let value = Signal::new(1);
    value.with(|_| value.set(2));
  });
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "was written inside its own `with`")]
fn update_inside_its_own_with_untracked_panics() {
  within(20, || {
    let value = Signal::new(1);
    value.with_untracked(|_| value.update(|value| *value += 1));
  });
}

#[test]
fn another_signal_is_written_inside_with() {
  let (value, other) = (Signal::new(1), Signal::new(0));
  value.with(|value| other.set(*value));
  value.set(2);
  assert_eq!((value.get(), other.get()), (2, 1));
}

#[test]
fn a_signal_is_read_inside_its_own_with_while_another_thread_waits_to_write_it() {
  let read = within(20, || {
    let value = Signal::new(1);
    let written = value.clone();
    value.with(|outer| {
      let writer = std::thread::spawn(move || written.set(2));
      // Long enough for the writer to be waiting for the lock.
      std::thread::sleep(std::time::Duration::from_millis(100));
      let inner = value.get_untracked();
      (*outer, inner, writer)
    })
  });
  let (outer, inner, writer) = read;
  writer.join().unwrap();
  assert_eq!((outer, inner), (1, 1));
}

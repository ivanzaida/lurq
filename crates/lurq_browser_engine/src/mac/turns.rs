//! Work for a later turn of the main thread, which is the browser's.

use std::{
  cell::{Cell, RefCell},
  collections::HashMap,
  pin::Pin,
  sync::Arc,
  task::{Context, Wake, Waker},
  time::Duration,
};

use dispatch2::{DispatchQueue, DispatchTime};

use super::Result;
use crate::{Pending, pending::pending};

/// The main thread, for work from any other.
#[derive(Clone)]
pub(crate) struct Queue;

impl Queue {
  pub(crate) fn here() -> Result<Self> {
    Ok(Self)
  }

  pub(crate) fn run(&self, work: impl FnOnce() + Send + 'static) -> bool {
    DispatchQueue::main().exec_async(work);
    true
  }
}

thread_local! {
  static LATER: RefCell<HashMap<u64, Box<dyn FnOnce()>>> = RefCell::default();
  static NEXT: Cell<u64> = const { Cell::new(0) };
  static TASKS: RefCell<HashMap<u64, Task>> = RefCell::default();
}

fn keep(work: impl FnOnce() + 'static) -> u64 {
  let number = NEXT.replace(NEXT.get() + 1);
  LATER.with_borrow_mut(|later| later.insert(number, Box::new(work)));
  number
}

fn run(number: u64) {
  let work = LATER.with_borrow_mut(|later| later.remove(&number));
  if let Some(work) = work {
    work();
  }
}

type Task = Pin<Box<dyn Future<Output = ()>>>;

struct Woken(u64);

impl Wake for Woken {
  fn wake(self: Arc<Self>) {
    Queue.run(move || go_on(&self));
  }
}

fn go_on(task: &Arc<Woken>) {
  let Some(mut work) = TASKS.with_borrow_mut(|tasks| tasks.remove(&task.0)) else {
    return;
  };
  let waker = Waker::from(Arc::clone(task));
  if work.as_mut().poll(&mut Context::from_waker(&waker)).is_pending() {
    TASKS.with_borrow_mut(|tasks| tasks.insert(task.0, work));
  }
}

/// Work that waits for the browser's answers, on this thread.
pub(crate) fn spawn(work: impl Future<Output = ()> + 'static) {
  let number = NEXT.replace(NEXT.get() + 1);
  TASKS.with_borrow_mut(|tasks| tasks.insert(number, Box::pin(work)));
  go_on(&Arc::new(Woken(number)));
}

/// What must not be done within a call of WebKit's.
pub(crate) fn next(work: impl FnOnce() + 'static) {
  let number = keep(work);
  Queue.run(move || run(number));
}

pub(crate) fn after(delay: Duration, work: impl FnOnce() + 'static) {
  let number = keep(work);
  let when = DispatchTime::try_from(delay).unwrap_or(DispatchTime::FOREVER);
  let _ = DispatchQueue::main().after(when, move || run(number));
}

/// A while, for work that waits.
pub(crate) fn pause(delay: Duration) -> Pending<()> {
  let (promise, over) = pending();
  after(delay, move || promise.keep(Ok(())));
  over
}

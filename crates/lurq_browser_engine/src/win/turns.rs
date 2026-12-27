//! Work for a later turn of the browser's thread.

use std::{
  cell::{Cell, RefCell},
  collections::HashMap,
  pin::Pin,
  sync::{Arc, Mutex},
  task::{Context, Wake, Waker},
  time::Duration,
};

use windows::{
  Foundation::{TimeSpan, TypedEventHandler},
  System::{DispatcherQueue, DispatcherQueueHandler, DispatcherQueueTimer},
  core::Result,
};

use crate::{Pending, pending::pending};

/// The browser's thread, for work from any other.
#[derive(Clone)]
pub(crate) struct Queue(DispatcherQueue);

impl Queue {
  pub(crate) fn here() -> Result<Self> {
    DispatcherQueue::GetForCurrentThread().map(Self)
  }

  /// False where the thread takes no more.
  pub(crate) fn run(&self, work: impl FnOnce() + Send + 'static) -> bool {
    let work = Mutex::new(Some(work));
    self
      .0
      .TryEnqueue(&DispatcherQueueHandler::new(move || {
        let work = work.lock().unwrap().take();
        if let Some(work) = work {
          work();
        }
        Ok(())
      }))
      .unwrap_or(false)
  }
}

type Work = (Option<DispatcherQueueTimer>, Box<dyn FnOnce()>);

thread_local! {
  static LATER: RefCell<HashMap<u64, Work>> = RefCell::default();
  static NEXT: Cell<u64> = const { Cell::new(0) };
}

fn keep(timer: Option<DispatcherQueueTimer>, work: impl FnOnce() + 'static) -> u64 {
  let number = NEXT.replace(NEXT.get() + 1);
  LATER.with_borrow_mut(|later| later.insert(number, (timer, Box::new(work))));
  number
}

fn run(number: u64) {
  let work = LATER.with_borrow_mut(|later| later.remove(&number));
  if let Some((_, work)) = work {
    work();
  }
}

type Task = Pin<Box<dyn Future<Output = ()>>>;

thread_local! {
  static TASKS: RefCell<HashMap<u64, Task>> = RefCell::default();
}

struct Woken(u64, Queue);

impl Wake for Woken {
  fn wake(self: Arc<Self>) {
    let again = Arc::clone(&self);
    self.1.run(move || go_on(&again));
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
  if let Ok(queue) = Queue::here() {
    let number = NEXT.replace(NEXT.get() + 1);
    TASKS.with_borrow_mut(|tasks| tasks.insert(number, Box::pin(work)));
    go_on(&Arc::new(Woken(number, queue)));
  }
}

/// What must not be done within a handler of WebView2's.
pub(crate) fn next(work: impl FnOnce() + 'static) {
  let number = keep(None, work);
  let _ = Queue::here().map(|queue| queue.run(move || run(number)));
}

pub(crate) fn after(delay: Duration, work: impl FnOnce() + 'static) {
  let begin = || -> Result<()> {
    let timer = DispatcherQueue::GetForCurrentThread()?.CreateTimer()?;
    timer.SetInterval(TimeSpan {
      Duration: i64::try_from(delay.as_nanos() / 100).unwrap_or(i64::MAX),
    })?;
    timer.SetIsRepeating(false)?;
    let number = keep(Some(timer.clone()), work);
    timer.Tick(&TypedEventHandler::new(move |_, _| {
      run(number);
      Ok(())
    }))?;
    timer.Start()
  };
  let _ = begin();
}

/// A while, for work that waits.
pub(crate) fn pause(delay: Duration) -> Pending<()> {
  let (promise, over) = pending();
  after(delay, move || promise.keep(Ok(())));
  over
}

/// Lets go of all that waits, and of what it holds of WebView2's: let go of as the thread ends, a page ends the whole
/// process.
pub(crate) fn end() {
  drop(TASKS.take());
  drop(LATER.take());
}

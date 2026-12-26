use std::{
  any::Any,
  cell::{Cell, RefCell},
  collections::HashMap,
  marker::PhantomData,
  rc::Rc,
  sync::Arc,
  time::{Duration, Instant},
};

use crate::{
  OnRequest, Reply, Request,
  pending::ON_THE_BROWSERS_THREAD,
  sys::{Result, turns::Queue},
};

type Answered<T> = Box<dyn FnOnce(Option<T>)>;

struct OfPage {
  page: u64,
  value: Box<dyn Any>,
  /// What is to be done with it where its page is over.
  refuse: fn(Box<dyn Any>),
  /// Since when, where the page stands still until it is answered.
  holds: Option<Instant>,
}

thread_local! {
  static KEPT: RefCell<HashMap<u64, OfPage>> = RefCell::default();
  static NEXT: Cell<u64> = const { Cell::new(0) };
}

/// A value that stays on the browser's thread, held from any.
pub(crate) struct Kept<T: 'static> {
  id: Option<u64>,
  queue: Queue,
  kind: PhantomData<fn() -> T>,
}

impl<T: 'static> Kept<T> {
  pub(crate) fn new(page: u64, value: T) -> Result<Self> {
    Self::refused_by(page, value, drop, false)
  }

  fn refused_by(page: u64, value: T, refuse: fn(Box<dyn Any>), holds: bool) -> Result<Self> {
    let queue = Queue::here()?;
    let id = NEXT.replace(NEXT.get() + 1);
    let value = Box::new(value);
    KEPT.with_borrow_mut(|kept| {
      kept.insert(
        id,
        OfPage {
          page,
          value,
          refuse,
          holds: holds.then(Instant::now),
        },
      )
    });
    Ok(Self {
      id: Some(id),
      queue,
      kind: PhantomData,
    })
  }

  /// `None` on any other thread.
  pub(crate) fn take(mut self) -> Option<T> {
    let kept = KEPT.with_borrow_mut(|kept| kept.remove(&self.id.take()?))?;
    kept.value.downcast().ok().map(|value| *value)
  }
}

impl<T: 'static> Drop for Kept<T> {
  fn drop(&mut self) {
    let Some(id) = self.id.take() else { return };
    let forget = move || drop(KEPT.with_borrow_mut(|kept| kept.remove(&id)));
    if ON_THE_BROWSERS_THREAD.get() {
      return forget();
    }
    self.queue.run(forget);
  }
}

/// For how long the page has stood still for the app to answer it.
pub(crate) fn stands_still(page: u64) -> Option<Duration> {
  let since = |kept: &OfPage| kept.holds.filter(|_| kept.page == page);
  KEPT
    .with_borrow(|kept| kept.values().filter_map(since).min())
    .map(|since| since.elapsed())
}

/// Refuses what the pages closed still ask: in WebView2 a page closed with its menu unanswered ends the whole process.
/// Let go of and not refused, the browser would do as it does by itself: save the file, open a dialog of its own.
pub(crate) fn let_go(closes: impl Fn(u64) -> bool) {
  let left: Vec<_> = KEPT.with_borrow_mut(|kept| kept.extract_if(|_, kept| closes(kept.page)).collect());
  left.into_iter().for_each(|(_, kept)| (kept.refuse)(kept.value));
}

fn refuse<T: 'static>(answered: Box<dyn Any>) {
  if let Ok(answered) = answered.downcast::<Answered<T>>() {
    answered(None);
  }
}

/// Has the app answer, and answers what it leaves.
pub(crate) fn asker(on_request: &OnRequest) -> Rc<dyn Fn(Request)> {
  let on = Arc::clone(on_request);
  Rc::new(move |request| {
    if let Some(left) = on(request) {
      left.by_default();
    }
  })
}

/// A reply that may come from any thread, for `answered`, which stays on this one.
pub(crate) fn reply<T: Send + 'static>(page: u64, answered: impl FnOnce(Option<T>) + 'static) -> Result<Reply<T>> {
  reply_of(page, false, answered)
}

/// The same, for what the page stands still until it is given.
pub(crate) fn awaited<T: Send + 'static>(page: u64, answered: impl FnOnce(Option<T>) + 'static) -> Result<Reply<T>> {
  reply_of(page, true, answered)
}

fn reply_of<T: Send + 'static>(page: u64, holds: bool, answered: impl FnOnce(Option<T>) + 'static) -> Result<Reply<T>> {
  let queue = Queue::here()?;
  let answered: Answered<T> = Box::new(answered);
  let kept = Kept::refused_by(page, answered, refuse::<T>, holds)?;
  Ok(Reply::new(move |answer| {
    queue.run(move || {
      if let Some(answered) = kept.take() {
        answered(answer);
      }
    });
  }))
}

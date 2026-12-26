//! What goes on in a page after something was done to it.

use std::{
  cell::Cell,
  collections::HashSet,
  rc::Rc,
  time::{Duration, Instant},
};

use crate::{
  Error, Settle, Settled, kept,
  pending::Promise,
  sys::{Host, Hosted, turns},
};

const TICK: Duration = Duration::from_millis(40);
const LATE: Duration = Duration::from_millis(250);
/// A page that changes all the time, a clock in it, counts as settled where nothing else happened for so long.
const RESTLESS: Duration = Duration::from_millis(1500);
/// Which document it is, how often it changed, and whether it is all there.
pub(crate) const STIRS: &str = "(() => {
  if (!globalThis.lurqStirs) {
    let stirs = 0;
    new MutationObserver(all => { stirs += all.length })
      .observe(document, { childList: true, characterData: true, subtree: true });
    globalThis.lurqStirs = () => stirs;
  }
  return [`${performance.timeOrigin} ${lurqStirs()}`, document.readyState === 'complete'];
})()";

/// Whose a request is, and its number.
pub(crate) type Sent = (String, String);

/// What the document says of itself, asked again as it answers: a page that is held by a script answers late.
#[derive(Default)]
struct Look {
  is_asked: Cell<bool>,
  asked: Cell<Option<Instant>>,
  said: Cell<Option<(String, bool)>>,
}

impl Look {
  fn again(self: &Rc<Self>, page: &Hosted) {
    if self.is_asked.replace(true) {
      return;
    }
    self.asked.set(Some(Instant::now()));
    let look = Rc::clone(self);
    page.stirs(move |said| {
      look.said.set(said);
      look.is_asked.set(false);
    });
  }

  /// A script holds the page.
  fn is_late(&self) -> bool {
    self.is_asked.get() && self.asked.get().is_some_and(|asked| asked.elapsed() > LATE)
  }
}

/// Answers once the page settled. `before` are the requests that do not count.
pub(crate) fn settled(id: u64, before: HashSet<Sent>, settle: Settle, answer: Promise<Settled>) {
  turns::spawn(async move {
    answer.keep(settles(id, before, settle).await);
  });
}

async fn settles(id: u64, before: HashSet<Sent>, settle: Settle) -> Result<Settled, Error> {
  let begun = Instant::now();
  let (mut still, mut there) = (begun, begun);
  let look = Rc::new(Look::default());
  let mut stirs = None;
  loop {
    let Some(page) = Host::page(id).filter(|page| page.alive.fallen.get().is_none()) else {
      if !Host::is_leaving(id) {
        return Err(Error::Crashed);
      }
      if begun.elapsed() >= settle.limit {
        return Ok(Settled::Busy);
      }
      (still, there) = (Instant::now(), Instant::now());
      let _ = turns::pause(TICK).await;
      continue;
    };
    // An app takes a moment to answer by itself: to open a window that a link asks for.
    let held = kept::stands_still(id);
    if held.is_some_and(|held| held > LATE) {
      return Ok(Settled::Waits);
    }
    let asks = held.is_some() || page.sends_since(&before);
    let said = look.said.take();
    look.again(&page);
    drop(page);
    let now = Instant::now();
    match said {
      Some((stirred, true)) if !asks && !is_loading(id) => {
        if stirs.as_ref() != Some(&stirred) {
          (still, stirs) = (now, Some(stirred));
        }
      }
      // Not a word yet: the last one stands.
      None if !asks && !is_loading(id) && !look.is_late() => {}
      _ => (still, there) = (now, now),
    }
    if stirs.is_some() && (still.elapsed() >= settle.quiet || there.elapsed() >= settle.quiet.max(RESTLESS)) {
      return Ok(Settled::Quiet);
    }
    if begun.elapsed() >= settle.limit {
      return Ok(Settled::Busy);
    }
    let _ = turns::pause(TICK).await;
  }
}

fn is_loading(id: u64) -> bool {
  Host::page(id).is_some_and(|page| page.is_loading())
}

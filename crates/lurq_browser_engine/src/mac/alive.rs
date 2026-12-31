//! A page falls and comes back, hangs, hides and sleeps.

use std::{
  cell::{Cell, RefCell},
  rc::Rc,
  time::{Duration, Instant},
};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_web_kit::{WKMediaPlaybackState, WKNavigation};
use serde_json::json;

use super::{Host, Way, asks::address, hosted::Hosted, turns, world};
use crate::{Cause, Crash, Error, Life, PageEvent, Part, Unseen, What, kept, page::Asked};

/// A script that keeps the page from leaving it for longer has the page made anew: WebKit ends none.
const PATIENCE: Duration = Duration::from_secs(2);
/// A dialog that is there for less may be one of many that a script opens without end.
const DIALOG: Duration = Duration::from_millis(100);
/// After a press or a key, as Chromium has it.
const STUCK: Duration = Duration::from_secs(5);
const ONCE_MORE: Duration = Duration::from_millis(100);
/// A page that may not sleep yet is looked at again no sooner.
const SOON: Duration = Duration::from_secs(1);
/// WebKit tells of a process that ended within so long.
const ENDS: Duration = Duration::from_millis(500);
/// A page takes in that it is hidden before it stands still.
const HIDES: Duration = Duration::from_millis(200);

/// WebKit tells that a page's process ended, and not why.
const UNKNOWN: Crash = Crash {
  of: Part::Page,
  why: Cause::Unknown,
  code: 0,
};

pub(crate) struct Alive {
  /// Until the page is there again.
  pub(crate) fallen: Cell<Option<Crash>>,
  /// Whether a script of ours was heard: one that never was may be starting.
  answered: Cell<bool>,
  pub(super) stuck: Cell<bool>,
  /// Whether an answer is waited for already, and whether a person did something in the page since it was asked.
  asked: Cell<bool>,
  pressed: Cell<bool>,
  pub(super) loading: Cell<bool>,
  /// Until the document that comes takes the place of the one that is there.
  pub(super) on_its_way: Cell<bool>,
  /// While it is seen whether a script holds it, what is asked of its scripts waits.
  frees: Cell<bool>,
  waits: RefCell<Vec<Asked>>,
  /// Who is to be told that the process ended, once the page is as it is after the fall.
  owed: RefCell<Vec<Box<dyn FnOnce()>>>,
  /// How many scripts of the app's are to be answered.
  pub(super) owes: Cell<usize>,
  /// Its document came, and no script of ours in it was heard.
  pub(super) comes: Cell<bool>,
  /// How many documents it was to have.
  pub(super) documents: Cell<u64>,
  /// The app loads it again, so it is asked whether to send the form that led to it once more.
  pub(super) may_resend: Cell<bool>,
  hidden: Cell<bool>,
  asleep: Cell<bool>,
  /// The page stands still in a dialog of ours until this is called.
  sleeps: RefCell<Option<RcBlock<dyn Fn()>>>,
  /// When something was last asked of it.
  used: Cell<Instant>,
  /// Whether it will be looked at for having slept long enough.
  watched: Cell<bool>,
}

impl Default for Alive {
  fn default() -> Self {
    Self {
      fallen: Cell::default(),
      answered: Cell::default(),
      stuck: Cell::default(),
      asked: Cell::default(),
      pressed: Cell::default(),
      loading: Cell::default(),
      on_its_way: Cell::default(),
      frees: Cell::default(),
      waits: RefCell::default(),
      owed: RefCell::default(),
      owes: Cell::default(),
      comes: Cell::default(),
      documents: Cell::default(),
      may_resend: Cell::default(),
      hidden: Cell::default(),
      asleep: Cell::default(),
      sleeps: RefCell::default(),
      used: Cell::new(Instant::now()),
      watched: Cell::default(),
    }
  }
}

impl Alive {
  pub(super) fn answers(&self) {
    self.answered.set(true);
  }
}

impl Hosted {
  pub(super) fn fall(self: &Rc<Self>) {
    let crash = UNKNOWN;
    self.plan.crashed(crash);
    self.alive.fallen.set(Some(crash));
    self.plan.fell.set(Some(crash));
    self.plan.leaves.set(false);
    self.coming.told.set(0);
    self.coming.asks.set(false);
    let alive = &self.alive;
    for off in [
      &alive.stuck,
      &alive.loading,
      &alive.on_its_way,
      &alive.asked,
      &alive.answered,
      &alive.comes,
    ] {
      off.set(false);
    }
    self.wakes();
    if let Some(address) = self.plan.going.take() {
      *self.plan.at.borrow_mut() = Some(address);
    }
    self.frames.borrow_mut().clear();
    self.traffic.clear();
    self.hand.lets_go();
    kept::let_go(|of| of == self.id);
    if self.plan.is_revived() {
      self.plan.wait();
      let (plan, watched) = (Rc::clone(&self.plan), self.plan.watched.get());
      turns::next(move || {
        // It may have been told to go elsewhere meanwhile, or to stop.
        if plan.watched.get() == watched && plan.comes_back() {
          plan.revive(Way::Again);
        }
      });
    } else {
      self.plan.lie(Life::Crashed(crash));
    }
    self.alive.owed.take().into_iter().for_each(|work| work());
  }

  /// WebKit answers what was asked of a process that ended before it tells of the end.
  pub(super) fn once_fallen(self: &Rc<Self>, work: impl FnOnce() + 'static) {
    self.alive.owed.borrow_mut().push(Box::new(work));
    let page = Rc::downgrade(self);
    let delay = if self.alive.fallen.get().is_some() {
      Duration::ZERO
    } else {
      ENDS
    };
    turns::after(delay, move || {
      if let Some(page) = page.upgrade() {
        page.alive.owed.take().into_iter().for_each(|work| work());
      }
    });
  }

  /// A person did something in the page.
  pub(super) fn is_waited_for(self: &Rc<Self>) {
    self.alive.pressed.set(true);
    if self.alive.answered.get() && !self.alive.asked.replace(true) {
      self.is_to_answer();
    }
  }

  /// Once an answer is late, the page is stuck until it comes.
  fn is_to_answer(self: &Rc<Self>) {
    let is_over = Rc::new(Cell::new(false));
    let (page, over) = (Rc::downgrade(self), Rc::clone(&is_over));
    let again = page.clone();
    world::once_answers(&self.view, move || {
      over.set(true);
      let Some(page) = page.upgrade() else { return };
      if page.alive.stuck.get() {
        page.is_awake_again();
      }
      if !page.alive.pressed.take() {
        return page.alive.asked.set(false);
      }
      // What a person did may reach the page after what it was asked, and it hangs on that as often as not.
      turns::after(ONCE_MORE, move || {
        if let Some(page) = again.upgrade() {
          page.is_to_answer();
        }
      });
    });
    let page = Rc::downgrade(self);
    turns::after(STUCK, move || {
      let page = page
        .upgrade()
        .filter(|page| !is_over.get() && kept::stands_still(page.id).is_none());
      if let Some(page) = page {
        page.hang();
      }
    });
  }

  /// Of a process that ended WebKit gives the answer too, and a script is refused there.
  fn is_awake_again(self: &Rc<Self>) {
    let page = Rc::downgrade(self);
    world::ask(&self.view, None, "0", move |said| {
      if let Some(page) = page.upgrade()
        && said.is_ok()
        && page.alive.stuck.replace(false)
      {
        page.plan.say(PageEvent::Life(Life::Awake));
      }
    });
  }

  fn hang(&self) {
    // One that comes back is looked after already.
    if self.alive.fallen.get().is_some() || self.alive.asleep.get() || self.alive.stuck.replace(true) {
      return;
    }
    if self.plan.of.journal.options().is_on() {
      self.plan.of.journal.write(What::Stuck);
    }
    self.plan.say(PageEvent::Life(Life::Stuck));
  }

  /// Of one that is seen it is not told that its process ended.
  pub(super) fn once_answers(&self, then: impl FnOnce(Result<(), Error>) + 'static) {
    match self.is_seen() {
      true => world::once_answers(&self.view, move || then(Ok(()))),
      // WebKit may have one nobody sees stand still, until a script is asked.
      false => world::ask(&self.view, None, "0", move |said| then(said.map(drop))),
    }
  }

  /// A page held by a script that never ends goes nowhere, whatever it is told. One that answers is not held.
  fn free(self: &Rc<Self>, way: Way) {
    if !self.alive.answered.get() || self.alive.frees.replace(true) {
      return;
    }
    let held = Rc::new(Cell::new(true));
    let (page, answered) = (Rc::downgrade(self), Rc::clone(&held));
    self.once_answers(move |_| {
      answered.set(false);
      if let Some(page) = page.upgrade() {
        page.is_free();
      }
    });
    self.leaves_if(PATIENCE, way, held, self.alive.documents.get());
  }

  fn leaves_if(self: &Rc<Self>, delay: Duration, way: Way, held: Rc<Cell<bool>>, documents: u64) {
    let page = Rc::downgrade(self);
    turns::after(delay, move || {
      let Some(page) = page.upgrade().filter(|_| held.get()) else {
        return;
      };
      if page.alive.documents.get() != documents || page.alive.fallen.get().is_some() {
        return page.is_free();
      }
      match kept::stands_still(page.id) {
        None => page.leaves(way),
        // One dialog after another may never end, and one that a person is to answer stands.
        Some(since) if since < DIALOG => page.leaves_if(DIALOG, way, held, documents),
        Some(_) => page.is_free(),
      }
    });
  }

  fn is_free(self: &Rc<Self>) {
    self.alive.frees.set(false);
    self.alive.waits.take().into_iter().for_each(|asks| asks(Ok(self)));
  }

  /// Does the work, once a script that never ends is known not to hold the page.
  pub(super) fn once_free(self: &Rc<Self>, work: Asked) {
    match self.alive.frees.get() {
      true => self.alive.waits.borrow_mut().push(work),
      false => work(Ok(self)),
    }
  }

  /// Its process is let go of with the view, and what it was at is in the new one, which the page comes back in.
  fn leaves(&self, way: Way) {
    // SAFETY: called on the main thread.
    let past = unsafe { self.view.interactionState() };
    let plan = Rc::clone(&self.plan);
    let past = match way {
      Way::To(address) => {
        *plan.at.borrow_mut() = Some(address);
        None
      }
      _ => past,
    };
    plan.fell.set(Some(UNKNOWN));
    plan.leaves.set(true);
    plan.wait();
    for asks in self.alive.waits.take() {
      plan.waits(asks);
    }
    plan.again(past);
  }

  pub(crate) fn stop(self: &Rc<Self>) {
    // SAFETY: called on the main thread.
    unsafe { self.view.stopLoading() };
    self.free(Way::Again);
  }

  /// Where it goes, if anywhere.
  pub(crate) fn act(self: &Rc<Self>, way: Way) -> Option<Retained<WKNavigation>> {
    // Until its dialog is answered a page goes nowhere.
    kept::let_go(|of| of == self.id);
    let is_there = self.alive.fallen.get().is_none();
    let may_resend = is_there && matches!(way, Way::Again);
    self.alive.may_resend.set(may_resend);
    // SAFETY: called on the main thread.
    let goes = unsafe {
      match &way {
        Way::To(address) => self.go(address),
        Way::Again | Way::Unsent => match self.view.backForwardList().currentItem() {
          Some(now)
            if self
              .plan
              .at
              .borrow()
              .as_ref()
              .is_none_or(|at| *at == address(Some(&now.URL()))) =>
          {
            self.view.reload()
          }
          _ => self.plan.at.borrow().as_ref().and_then(|at| self.go(at)),
        },
        Way::Back => self.view.goBack(),
        Way::Forward => self.view.goForward(),
      }
    };
    if goes.is_some() && is_there {
      self.free(way);
    }
    goes
  }

  /// Comes back in its own view.
  pub(super) fn comes(self: &Rc<Self>, way: Way) {
    if let Way::To(address) = &way {
      *self.plan.going.borrow_mut() = Some(address.clone());
    }
    self.coming.told.set(self.coming.told.get() + 1);
    let goes = self.act(way);
    let is_going = goes.is_some();
    self.coming.goes.replace(goes);
    if let Some(crash) = self.alive.fallen.get().filter(|_| !is_going) {
      self.plan.lie(Life::Crashed(crash));
    }
  }

  pub(crate) fn is_loading(&self) -> bool {
    self.alive.loading.get()
  }

  fn is_seen(&self) -> bool {
    self.plan.seen.get() == Some(true)
  }

  /// Someone came to see it, or the last went.
  pub(crate) fn look(self: &Rc<Self>) {
    if self.is_seen() {
      self.wake();
    }
    self.hide(self.plan.is_to_hide());
    self.rest();
  }

  /// Something is asked of it.
  pub(crate) fn used(self: &Rc<Self>) {
    self.alive.used.set(Instant::now());
    self.wake();
    self.rest();
  }

  fn hide(&self, hide: bool) {
    if self.alive.hidden.replace(hide) == hide {
      return;
    }
    self.plan.stage().show(!hide);
    self.plan.stage().has_focus(!hide);
  }

  fn wake(self: &Rc<Self>) {
    if self.alive.asleep.replace(false) {
      self.wakes();
      self.hide(self.plan.is_to_hide());
      self.plan.say(PageEvent::Life(Life::Awake));
    }
  }

  /// Its scripts go on.
  pub(super) fn wakes(&self) {
    let sleeps = self.alive.sleeps.take();
    if let Some(over) = sleeps {
      over.call(());
    }
  }

  fn sleeps_after(&self) -> Option<Duration> {
    // One that knows of another is in one process with it, and would have it stand still too.
    match self.plan.of.options.unseen {
      Unseen::Asleep { after } if !self.is_seen() && !self.plan.is_held_awake() && !self.plan.is_related.get() => {
        Some(after)
      }
      _ => None,
    }
  }

  fn rest(self: &Rc<Self>) {
    let Some(after) = self.sleeps_after() else { return };
    Host::crowds(self.plan.of.engine);
    if !self.alive.watched.replace(true) {
      self.look_after(after);
    }
  }

  fn look_after(self: &Rc<Self>, delay: Duration) {
    let page = Rc::downgrade(self);
    turns::after(delay, move || {
      if let Some(page) = page.upgrade() {
        page.tire();
      }
    });
  }

  fn tire(self: &Rc<Self>) {
    let after = self.sleeps_after().filter(|_| !self.alive.asleep.get());
    let Some(after) = after else {
      self.alive.watched.set(false);
      return;
    };
    let left = after.saturating_sub(self.alive.used.get().elapsed());
    if !left.is_zero() {
      self.look_after(left);
    } else if self.is_busy() {
      self.look_after(after.max(SOON));
    } else {
      self.alive.watched.set(false);
      self.sleep();
    }
  }

  fn is_busy(&self) -> bool {
    let alive = &self.alive;
    let owes = kept::stands_still(self.id).is_some() || alive.asked.get() || alive.owes.get() > 0;
    alive.loading.get() || alive.fallen.get().is_some() || !alive.answered.get() || owes
  }

  /// Unless something plays in it.
  fn sleep(self: &Rc<Self>) {
    let (page, used) = (Rc::downgrade(self), self.alive.used.get());
    let told = RcBlock::new(move |plays: WKMediaPlaybackState| {
      let page = page.upgrade().filter(|page| page.sleeps_after().is_some());
      let Some(page) = page.filter(|page| page.alive.used.get() == used && !page.alive.asleep.get()) else {
        return;
      };
      if plays == WKMediaPlaybackState::Playing {
        page.alive.used.set(Instant::now());
        return page.rest();
      }
      page.hide(true);
      page.alive.asleep.set(true);
      let page = Rc::downgrade(&page);
      turns::after(HIDES, move || {
        if let Some(page) = page.upgrade().filter(|page| page.alive.asleep.get()) {
          let stands = format!("alert({})", json!(page.plan.of.secret));
          world::ask(&page.view, None, &stands, |_| {});
        }
      });
    });
    // SAFETY: the block takes what WebKit gives.
    unsafe { self.view.requestMediaPlaybackStateWithCompletionHandler(&told) };
  }

  /// The page stands still in a dialog of ours: no script of it runs until that is over.
  pub(super) fn sleeps(&self, over: RcBlock<dyn Fn()>) {
    if !self.alive.asleep.get() {
      return over.call(());
    }
    *self.alive.sleeps.borrow_mut() = Some(over);
    self.plan.say(PageEvent::Life(Life::Asleep));
  }
}

impl Host {
  /// Whether the page is not there for being made anew, with no crash.
  pub(crate) fn is_leaving(id: u64) -> bool {
    Self::plan(id).is_some_and(|plan| plan.leaves.get())
  }

  /// Has those of the pages nobody sees that were used longest ago sleep, where more are awake than may be.
  fn crowds(engine: u64) {
    let limited = Self::with(engine, |host| {
      host.options.awake.is_some() && !std::mem::replace(&mut host.crowded, true)
    });
    if limited == Some(true) {
      turns::after(SOON, move || Self::thin(engine));
    }
  }

  fn thin(engine: u64) {
    let most = Self::with(engine, |host| {
      host.crowded = false;
      host.options.awake
    });
    let Some(most) = most.flatten() else { return };
    let mut idle = Self::pages_of(engine);
    idle.retain(|page| page.sleeps_after().is_some() && !page.alive.asleep.get());
    let over = idle.len().saturating_sub(most);
    idle.sort_by_key(|page| page.alive.used.get());
    let (busy, tired): (Vec<_>, Vec<_>) = idle.into_iter().partition(|page| page.is_busy());
    tired.iter().take(over).for_each(|page| page.sleep());
    if tired.len() < over && !busy.is_empty() {
      Self::crowds(engine);
    }
  }
}

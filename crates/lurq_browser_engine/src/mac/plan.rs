//! What a page is made of, and made again of where its view does not come back.

use std::{
  cell::{Cell, OnceCell, RefCell},
  rc::Rc,
  sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
  },
  time::{Duration, Instant},
};

use objc2::{rc::Retained, runtime::AnyObject};
use objc2_web_kit::WKNavigation;
use serde_json::Value;

use super::{
  HOSTS, Host, asks,
  capture::{Bell, Capture},
  hosted::{Hosted, OnEvent, close, leave},
  makes::{self, Made},
  mtm,
  spoken::Spoken,
  stage::Stage,
  turns,
};
use crate::{
  Crash, Error, FrameSink, Journal, Life, PageEvent, PageOptions, Secrets, Unseen,
  page::{Asked, State},
  pending::Promise,
};

/// lurq knows a box's new size only once it has drawn it, a frame after the layout.
const SETTLES: Duration = Duration::from_millis(300);
const LOOK: Duration = Duration::from_millis(4);

/// As it comes from the thread that opened the page.
pub(super) struct Making {
  pub(super) id: u64,
  pub(super) engine: u64,
  pub(super) options: PageOptions,
  pub(super) sink: Arc<dyn FrameSink>,
  pub(super) bell: Arc<Bell>,
  pub(super) on_event: OnEvent,
  pub(super) state: Arc<Mutex<State>>,
  pub(super) journal: Journal,
  pub(super) secrets: Secrets,
  /// The name by which the two worlds of its documents tell each other, which no page knows.
  pub(super) secret: String,
  pub(super) held: Arc<AtomicUsize>,
  pub(super) spoken: Arc<Spoken>,
}

pub(crate) enum Way {
  To(String),
  Back,
  Forward,
  Again,
  /// As `Again` on macOS, where no form is sent twice.
  Unsent,
}

/// The page's size in physical pixels, and its scale.
pub(super) type Laid = ((u32, u32), f64);

/// A load, and who waits for it: its error is why it did not come.
pub(super) type Awaited = (Retained<WKNavigation>, Promise<Result<(), String>>);

pub(crate) struct Plan {
  pub(super) of: Making,
  stage: OnceCell<Retained<Stage>>,
  pub(super) capture: Capture,
  /// Where the page is; and where it goes, until it is there. `None` for one another page is to be let go in.
  pub(super) at: RefCell<Option<String>>,
  pub(super) going: RefCell<Option<String>>,
  /// As it was last seen, and whether it is seen now: `None` for one never shown.
  pub(super) laid: Cell<Option<Laid>>,
  pub(super) seen: Cell<Option<bool>>,
  falls: RefCell<Vec<Instant>>,
  /// The last fall, for the page to say so where it does not come back.
  pub(super) fell: Cell<Option<Crash>>,
  /// It is made anew only for a script that held it.
  pub(super) leaves: Cell<bool>,
  /// An agent waits for the page to be where it was sent.
  pub(super) loads: RefCell<Option<Awaited>>,
  /// By its number, who looks after the page as it comes back: the one before ends.
  pub(super) watched: Cell<u64>,
  /// As it is now, for a view made anew.
  pub(super) zoom: Cell<f64>,
  /// Whether it opened another, or was opened by one, and the two know of each other.
  pub(super) is_related: Cell<bool>,
  /// When it was last to be looked at, and whether that goes on.
  looked: Cell<Instant>,
  looks: Cell<bool>,
}

impl Plan {
  pub(super) fn new(of: Making, address: Option<String>) -> Rc<Self> {
    Rc::new(Self {
      zoom: Cell::new(of.options.zoom),
      stage: OnceCell::new(),
      capture: Capture::new(Arc::clone(&of.bell), Arc::clone(&of.sink), of.options.frame_rate),
      of,
      at: RefCell::new(address),
      going: RefCell::default(),
      laid: Cell::new(None),
      seen: Cell::new(None),
      falls: RefCell::default(),
      fell: Cell::default(),
      leaves: Cell::default(),
      loads: RefCell::default(),
      watched: Cell::default(),
      is_related: Cell::default(),
      looked: Cell::new(Instant::now()),
      looks: Cell::default(),
    })
  }

  pub(super) fn say(&self, event: PageEvent) {
    (self.of.on_event)(event);
  }

  pub(super) fn stage(&self) -> &Retained<Stage> {
    self.stage.get_or_init(|| Stage::new(mtm(), self.of.options.background))
  }

  pub(crate) fn zooms(&self, zoom: f64) {
    self.zoom.set(zoom);
    if let Some(page) = Host::page(self.of.id) {
      page.lay(self.laid.get().unwrap_or(((1280, 720), 1.0)));
    }
    self.say(PageEvent::Zoom(zoom));
  }

  /// WebKit has the focus of a page go by its window, and gives a window that is not the key one no move of the
  /// pointer: such a page would not know what is under it.
  pub(crate) fn focuses(&self, _has: bool) {}

  pub(super) fn is_held_awake(&self) -> bool {
    self.of.held.load(Ordering::Relaxed) > 0
  }

  pub(super) fn is_to_hide(&self) -> bool {
    self.seen.get() == Some(false) && self.of.options.unseen != Unseen::Awake && !self.is_held_awake()
  }

  /// WebKit has no protocol that would tell of anything.
  pub(crate) fn hears(&self, _event: String, _told: impl Fn(Value) + 'static) {}

  pub(super) fn make_unless_made(self: Rc<Self>) {
    if Host::page(self.of.id).is_none() {
      self.make(None);
    }
  }

  /// With where it was before, if that is to be there again.
  pub(super) fn make(self: &Rc<Self>, past: Option<Retained<AnyObject>>) {
    self.is_looked_at();
    let made = match makes::view(&self.of) {
      Ok(made) => made,
      Err(why) => return self.lie(Life::Failed(why)),
    };
    let hosted = self.host(made);
    match past {
      // SAFETY: a view of the same kind gave it.
      Some(past) => unsafe { hosted.view.setInteractionState(Some(&past)) },
      None => {
        let address = self.at.borrow().clone();
        if let Some(address) = address {
          hosted.go(&address);
        }
      }
    }
    // One that comes back is there with its document, and not before.
    let comes = self
      .fell
      .get()
      .filter(|_| self.at.borrow().is_some() && self.comes_back());
    if let Some(crash) = comes {
      hosted.alive.fallen.set(Some(crash));
      hosted.coming.told.set(1);
    }
    if comes.is_some() || self.is_open(&hosted) {
      self.is_there(&hosted);
    }
  }

  /// Takes a window that another page opened for its own.
  pub(super) fn adopt(self: &Rc<Self>, made: Made) {
    // One already made went nowhere yet.
    leave(self.of.id);
    makes::furnish(&self.of, &made);
    self.is_related.set(true);
    let hosted = self.host(made);
    if matches!(*self.of.state.lock().unwrap(), State::Open) || self.is_open(&hosted) {
      self.is_there(&hosted);
    }
    for goes in hosted.ears.waited() {
      asks::goes(&hosted, goes);
    }
  }

  fn is_there(&self, hosted: &Rc<Hosted>) {
    self.is_seen_again();
    hosted.look();
  }

  fn host(self: &Rc<Self>, made: Made) -> Rc<Hosted> {
    let hosted = Hosted::new(Rc::clone(self), made);
    self.stage().has(Some(&hosted.view));
    self.of.spoken.joins(&hosted.view);
    hosted.lay(self.laid.get().unwrap_or(((1280, 720), 1.0)));
    self.stage().show(true);
    self.stage().has_focus(true);
    HOSTS.with_borrow_mut(|all| all.pages.insert(self.of.id, Rc::clone(&hosted)));
    // Told before it goes anywhere: who relies on something of the view before knows it in time.
    self.say(PageEvent::Ready);
    hosted
  }

  /// The page is there: what waited for it is done. False where it was let go of meanwhile.
  pub(super) fn is_open(&self, hosted: &Rc<Hosted>) -> bool {
    let was = {
      let mut state = self.of.state.lock().unwrap();
      match &*state {
        State::Gone => State::Gone,
        _ => std::mem::replace(&mut *state, State::Open),
      }
    };
    match was {
      State::Gone => {
        close(self.of.id);
        return false;
      }
      State::Opening(asked) | State::Coming(asked) => asked.into_iter().for_each(|work| work(Ok(hosted))),
      _ => {}
    }
    self.say(PageEvent::Life(Life::Awake));
    true
  }

  /// Whether a page that fell once more is loaded again by itself.
  pub(super) fn is_revived(&self) -> bool {
    let revive = self.of.options.revive;
    let mut falls = self.falls.borrow_mut();
    falls.retain(|at| at.elapsed() < revive.within);
    let revived = falls.len() < revive.times;
    if revived {
      falls.push(Instant::now());
    }
    revived
  }

  /// What is asked of the page waits until it is there again.
  pub(super) fn wait(&self) {
    let mut state = self.of.state.lock().unwrap();
    *state = match std::mem::replace(&mut *state, State::Gone) {
      State::Gone => State::Gone,
      State::Opening(asked) | State::Coming(asked) => State::Coming(asked),
      State::Open | State::Down(_) => State::Coming(Vec::new()),
    };
  }

  /// Has it done once the page is there again.
  pub(super) fn waits(&self, asked: Asked) {
    if let State::Coming(all) = &mut *self.of.state.lock().unwrap() {
      all.push(asked);
    }
  }

  /// The page is not there until the app has it loaded again.
  pub(super) fn lie(&self, life: Life) {
    let why = match &life {
      Life::Failed(why) => Error::NoBrowser(why.clone()),
      _ => Error::Crashed,
    };
    let waited = {
      let mut state = self.of.state.lock().unwrap();
      match &mut *state {
        State::Gone => return,
        now => std::mem::replace(now, State::Down(why.clone())),
      }
    };
    if let State::Opening(asked) | State::Coming(asked) = waited {
      asked.into_iter().for_each(|work| work(Err(why.clone())));
    }
    self.say(PageEvent::Loading(false));
    self.say(PageEvent::Life(life));
  }

  pub(super) fn crashed(&self, crash: Crash) {
    if self.of.journal.options().is_on() {
      self.of.journal.write(crate::What::Crashed(crash));
    }
  }

  /// Who shows the page said to look at it. No event tells of a new size, so it is looked at for a while.
  pub(super) fn is_looked_at(self: &Rc<Self>) {
    self.looked.set(Instant::now());
    self.sees();
    if !self.looks.replace(true) {
      self.looks_again();
    }
  }

  fn looks_again(self: &Rc<Self>) {
    let plan = Rc::downgrade(self);
    turns::after(LOOK, move || {
      let Some(plan) = plan.upgrade() else { return };
      let is_over = plan.looked.get().elapsed() >= SETTLES;
      plan.sees();
      if is_over {
        plan.looks.set(false);
      } else {
        plan.looks_again();
      }
    });
  }

  fn sees(&self) {
    let was = self.seen.get();
    let Some(size) = self.of.sink.size() else {
      // Taken from one window to another it is in none for a moment.
      if was == Some(true) && self.looked.get().elapsed() >= SETTLES {
        self.seen.set(Some(false));
        self.capture.end();
        if let Some(page) = Host::page(self.of.id) {
          page.look();
        }
      }
      return;
    };
    let laid = (size, self.of.sink.scale());
    self.is_placed();
    if self.laid.get() == Some(laid) && was == Some(true) {
      return;
    }
    self.laid.set(Some(laid));
    self.seen.set(Some(true));
    self.is_seen_again();
    if let Some(page) = Host::page(self.of.id) {
      page.look();
    }
  }

  /// Has the page know where on the screen it is.
  pub(super) fn is_placed(&self) {
    if let Some(place) = self.of.sink.place() {
      self.stage().stands(Some(place));
    }
  }

  /// Has the frames taken, where the page is seen.
  pub(super) fn is_seen_again(&self) {
    if let (Some(true), Some(laid), Some(page)) = (self.seen.get(), self.laid.get(), Host::page(self.of.id)) {
      self.stage().show(true);
      let size = page.lay(laid);
      self.capture.begin(self.stage().windowNumber(), size);
    }
  }
}

impl Drop for Plan {
  fn drop(&mut self) {
    self.capture.end();
    if let Some(stage) = self.stage.get() {
      stage.show(false);
      stage.has(None);
      stage.close();
    }
  }
}

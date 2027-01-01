use std::{
  sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
  },
  time::{Duration, Instant, SystemTime},
};

use lurq::{
  app::component::{DevtoolsFormatter, DevtoolsInspectable},
  core::Signal,
};
use lurq_browser_engine::StaysAwake;

use crate::{WebPage, tell, times::Times};

/// How long an agent is said to be at work after an act of it: it thinks between two.
const LINGERS: Duration = Duration::from_secs(8);

/// Who works in a page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AtWork {
  /// No agent does: the page is the person's.
  NoAgent,
  Agent,
  /// The person took the page over: an agent waits until it is given back, and says so ([`WebPage::agent_wants`]).
  Person,
  /// The agent asks this of the person, in words of its own, and waits as above.
  Asks(String),
}

impl DevtoolsInspectable for AtWork {
  fn inspect(&self, formatter: &mut DevtoolsFormatter<'_>) {
    formatter.value_debug(self);
  }
}

/// What a person did in a page ([`WebPage::last_touch`]).
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Touch {
  /// A button of the mouse: pressed, dragged with, let go.
  Press,
  Key,
  /// It leads the focus nowhere.
  Wheel,
  /// Or a pen. Whether it taps or scrolls is not told.
  Finger,
  /// Text of an input method, or a composition that ended with none, as where the focus left.
  Text,
  /// Files or the like, dragged over the page or dropped there.
  Drag,
  /// Something chosen where it is not known how: an item of the page's menu, files in the system's dialog, or none
  /// there.
  Choice,
}

impl DevtoolsInspectable for Touch {
  fn inspect(&self, formatter: &mut DevtoolsFormatter<'_>) {
    formatter.value_debug(self);
  }
}

/// The hands in a page: those of a person, told by the view, and an agent's.
pub(crate) struct Hands {
  pub at_work: Signal<AtWork>,
  /// When a person last did something in the page, and how often they did.
  last: Mutex<Option<Instant>>,
  touched: Signal<u64>,
  last_touch: Signal<Option<Touch>>,
  /// They took it over, whatever an agent asked since.
  is_taken: AtomicBool,
  /// Whether an agent waits for the page they took over, how many of its calls do, and whether they told it no.
  wants: Signal<bool>,
  wanting: AtomicUsize,
  is_refused: AtomicBool,
  times: Mutex<Times>,
  /// What was already told to the agent of them.
  told: AtomicU64,
  acts: AtomicU64,
  /// An agent works in pages nobody sees as well.
  awake: Mutex<Option<StaysAwake>>,
}

impl Hands {
  pub fn new() -> Self {
    Self {
      at_work: Signal::new(AtWork::NoAgent),
      last: Mutex::default(),
      touched: Signal::new(0),
      last_touch: Signal::new(None),
      is_taken: AtomicBool::new(false),
      wants: Signal::new(false),
      wanting: AtomicUsize::new(0),
      is_refused: AtomicBool::new(false),
      times: Mutex::default(),
      told: AtomicU64::new(0),
      acts: AtomicU64::new(0),
      awake: Mutex::default(),
    }
  }

  pub fn person_is_in(&self, by: Touch) {
    self.times.lock().unwrap().touch(SystemTime::now());
    *self.last.lock().unwrap() = Some(Instant::now());
    // First, for who watches `touched` reads it there.
    tell(&self.last_touch, Some(by));
    self.touched.update(|touched| *touched += 1);
  }

  /// Whether the page is the person's now: held, or touched less than `rest` ago.
  pub fn is_persons(&self, rest: Duration) -> bool {
    let holds = |at: &AtWork| matches!(at, AtWork::Person | AtWork::Asks(_));
    self.at_work.with_untracked(holds) || self.last.lock().unwrap().is_some_and(|last| last.elapsed() < rest)
  }

  /// The page is a person's until it is let go of: `Person`, or `Asks`.
  pub fn hold(&self, by: AtWork) {
    self.times.lock().unwrap().hold(SystemTime::now());
    tell(&self.at_work, by);
    self.tells_wants();
  }

  fn let_go(&self) {
    tell(&self.at_work, AtWork::NoAgent);
    self.times.lock().unwrap().let_go(SystemTime::now());
    self.tells_wants();
  }

  /// Nobody saw what an agent asked. What they had taken over stays theirs.
  pub fn ends_asking(&self, asked: AtWork) {
    if self.is_taken.load(Ordering::Relaxed) {
      self.turn(asked, AtWork::Person);
    } else if self.turn(asked, AtWork::NoAgent) {
      self.times.lock().unwrap().let_go(SystemTime::now());
    }
    self.tells_wants();
  }

  pub fn is_taken_over(&self) -> bool {
    self.at_work.with_untracked(|at| *at == AtWork::Person)
  }

  pub fn is_refused(&self) -> bool {
    self.is_refused.load(Ordering::SeqCst)
  }

  /// An agent waits for the page for as long as this is held.
  pub fn want(&self) -> Wanting<'_> {
    self.wanting.fetch_add(1, Ordering::SeqCst);
    self.tells_wants();
    Wanting(self)
  }

  fn tells_wants(&self) {
    let is_wanted = || self.wanting.load(Ordering::SeqCst) > 0 && self.is_taken_over() && !self.is_refused();
    loop {
      let wants = is_wanted();
      tell(&self.wants, wants);
      // Another thread may have told the older of the two last.
      if is_wanted() == wants {
        return;
      }
    }
  }

  /// Whether it was a person's in one of these times, each from its first moment to its last.
  pub fn was_theirs(&self, at: &[(SystemTime, SystemTime)], rest: Duration) -> bool {
    let times = self.times.lock().unwrap();
    at.iter().any(|at| times.has(*at, rest))
  }

  /// Whether it was so. The person may take the page over at the same moment.
  pub fn turn(&self, from: AtWork, to: AtWork) -> bool {
    let mut is_turned = false;
    if self.at_work.with_untracked(|at| *at == from) {
      self.at_work.update(|at| {
        if *at == from {
          *at = to;
          is_turned = true;
        }
      });
    }
    is_turned
  }

  /// Whether a person was in the page since this was last asked.
  pub fn was_persons(&self) -> bool {
    let touches = self.touched.get_untracked();
    self.told.swap(touches, Ordering::Relaxed) != touches
  }
}

pub(crate) struct Wanting<'a>(&'a Hands);

impl Drop for Wanting<'_> {
  fn drop(&mut self) {
    self.0.wanting.fetch_sub(1, Ordering::SeqCst);
    self.0.tells_wants();
  }
}

impl WebPage {
  /// Who works in the page. Its view shows it, unless told not to (`WebView::shows_agent`).
  pub fn at_work(&self) -> &Signal<AtWork> {
    &self.0.hands.at_work
  }

  /// Whether an agent waits to go on in a page the person took over. Its view then asks them, unless told not to
  /// (`WebView::shows_agent`): [`give_back`](Self::give_back) allows it, and [`refuse_agent`](Self::refuse_agent) does
  /// not. It never goes on by itself.
  pub fn agent_wants(&self) -> &Signal<bool> {
    &self.0.hands.wants
  }

  /// Grows each time a person does something in the page, in any view of it: a press, a key, the wheel, a finger, a
  /// drag, text of an input method. What lurq draws over the page for it (a list, a calendar, a menu, a dialog) is of
  /// the page. What an agent or the app does there does not count, nor does a pointer that only passes.
  pub fn touched(&self) -> &Signal<u64> {
    &self.0.hands.touched
  }

  /// What a person last did in the page, `None` until they did something. It is set before [`touched`](Self::touched)
  /// grows, so who watches that reads the kind of each here. Watched itself, it tells only that the kind changed.
  ///
  /// For an app that gives the focus back to where the person had it, unless they put it elsewhere meanwhile: a press
  /// may have, and the wheel leads it nowhere. Only the last is kept: of a press and then the wheel, the wheel.
  pub fn last_touch(&self) -> &Signal<Option<Touch>> {
    &self.0.hands.last_touch
  }

  /// Whether the page is a person's now, as an agent's acts go by it: they took it over, or an agent asked them for
  /// something, or they did something there less than `rest` ago ([`touched`](Self::touched)).
  pub fn is_persons(&self, rest: Duration) -> bool {
    self.0.hands.is_persons(rest)
  }

  /// The person takes the page over: an agent's acts wait until it is given back, and its reads where
  /// `AgentOptions::reads_wait` says so.
  pub fn take_over(&self) {
    self.0.hands.is_taken.store(true, Ordering::Relaxed);
    self.0.hands.is_refused.store(false, Ordering::SeqCst);
    self.0.hands.hold(AtWork::Person);
    self.tells_of_the_focus();
  }

  /// The page is the agent's to go on in, or what it asked is done.
  pub fn give_back(&self) {
    self.0.hands.is_taken.store(false, Ordering::Relaxed);
    self.0.hands.is_refused.store(false, Ordering::SeqCst);
    self.0.hands.let_go();
    self.tells_of_the_focus();
  }

  /// The person keeps the page they took over. What the agent waits to do there is refused, and all that it asks for
  /// after, with no more questions, until the page is given back or taken over anew.
  pub fn refuse_agent(&self) {
    let hands = &self.0.hands;
    if hands.is_taken_over() {
      hands.is_refused.store(true, Ordering::SeqCst);
      hands.tells_wants();
    }
  }

  /// It reads, or does something: `acts`. A page the person took over is still theirs.
  pub(crate) fn agent_is_in(&self, acts: bool) {
    let hands = &self.0.hands;
    if acts {
      hands.turn(AtWork::NoAgent, AtWork::Agent);
      self.tells_of_the_focus();
    }
    hands
      .awake
      .lock()
      .unwrap()
      .get_or_insert_with(|| self.0.page.stay_awake());
    let act = hands.acts.fetch_add(1, Ordering::Relaxed) + 1;
    let page = Arc::downgrade(&self.0);
    self.0.page.after(LINGERS).then(move |_| {
      if let Some(page) = page.upgrade()
        && page.hands.acts.load(Ordering::Relaxed) == act
      {
        page.hands.turn(AtWork::Agent, AtWork::NoAgent);
        WebPage(Arc::clone(&page)).tells_of_the_focus();
        let awake = page.hands.awake.lock().unwrap().take();
        drop(awake);
      }
    });
  }
}

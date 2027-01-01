//! A page of the browser the system has as a lurq component: WebView2 on Windows, WebKit on macOS.
#![cfg(any(windows, target_os = "macos"))]

pub mod agent;
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}
mod hands;
mod life;
mod over;
mod sink;
mod times;
mod view;

use std::sync::{
  Arc, Mutex,
  atomic::{AtomicBool, Ordering},
};

use hands::Hands;
pub use hands::{AtWork, Touch};
pub use life::Life;
use lurq::{
  core::{Signal, SignalValue},
  images::CardFramesWay,
};
pub use lurq_browser_engine::{
  Area, At, Cause, Cookie, Crash, Data, Dialog, End, EngineOptions, Entries, Entry, Error, Fault, FrameStats, Items,
  Journal, JournalOptions, Lasts, Level, ListItem, Listening, MenuFor, MenuItem, MenuKind, Modifiers, OnRequest, Opens,
  Otherwise, PageOptions, Part, Pending, Permission, PickerFor, PickerKind, Profile, ProfileData, Question, Reply,
  Request, Revive, Right, Rule, Rules, SameSite, Settle, Settled, SignIn, Site, Sites, Snapshot, StaysAwake,
  Suggestion, Unseen, Watch, What,
};
use lurq_browser_engine::{Engine, FrameSink, Input, Key, Page, PageEvent};
use over::Over;
use sink::Sink;
pub use view::{WebView, WebViewHost};

#[derive(Clone)]
pub struct Browser(Engine);

impl Browser {
  pub fn start(options: EngineOptions) -> Result<Self, Error> {
    Engine::start(options).map(Self)
  }

  /// What a profile has, with no page of it open.
  pub fn data(&self, profile: &Profile) -> ProfileData {
    self.0.data(profile)
  }

  /// Ends a temporary profile: all that it held goes, and what the browser kept open for it. Its name is free at once:
  /// what is opened with it from here on is in another profile, which has nothing of this one.
  ///
  /// Pages of it that are open go on in it, and it ends with the last of them. So for one that lasts as long as its
  /// page, forget it once the page is opened. A page made for a window that one of them asks for (`Request::Window`)
  /// would be of the new profile, and is not taken. `ProfileData` that was asked for before is of the old one, as a
  /// page's own is: with no page of it open it answers `Error::Gone`.
  ///
  /// A kept profile is refused, and nothing of it is touched: `ProfileData::clear` removes what it has.
  pub fn forget(&self, profile: &Profile) -> Result<(), Error> {
    self.0.forget(profile)
  }

  pub fn open(&self, address: &str, options: PageOptions) -> WebPage {
    self.page(address, options, |engine, options, sink, hears| {
      engine.open(address, options, sink, hears)
    })
  }

  /// A page that goes nowhere yet, for one that asks for a window: `reply.give((&page).into())`. The two are of one
  /// profile.
  pub fn blank(&self, options: PageOptions) -> WebPage {
    self.page("", options, |engine, options, sink, hears| {
      engine.blank(options, sink, hears)
    })
  }

  fn page(
    &self,
    address: &str,
    mut options: PageOptions,
    make: impl FnOnce(&Engine, PageOptions, Arc<Sink>, Hears) -> Page,
  ) -> WebPage {
    let (over, sink) = (Over::new(), Arc::new(Sink::new()));
    let said = Said::new(address, options.zoom, over.clone());
    let (told, data) = (said.clone(), self.data(&options.profile));
    let (asks, drawn, shown) = (options.on_request, over.clone(), Arc::clone(&sink));
    options.on_request = Arc::new(move |request| {
      let left = asks(request)?;
      // Where nobody can answer, a page is not to wait.
      match shown.is_in_a_view() || drawn.is_agents(&left) {
        true => drawn.show(left),
        false => Some(left),
      }
    });
    let page = make(
      &self.0,
      options,
      Arc::clone(&sink),
      Box::new(move |event| told.hear(event)),
    );
    WebPage(Arc::new(Opened {
      page,
      sink,
      said,
      data,
      over,
      hands: Hands::new(),
      #[cfg(target_os = "macos")]
      known: agent::Known::default(),
      stands: Mutex::default(),
      focused: Mutex::default(),
    }))
  }
}

type Hears = Box<dyn Fn(PageEvent) + Send + Sync>;

impl From<&WebPage> for Opens {
  fn from(page: &WebPage) -> Self {
    Self::In(page.0.page.clone())
  }
}

/// Its signals belong to no component, so only those that read them render.
#[derive(Clone)]
pub struct WebPage(Arc<Opened>);

struct Opened {
  page: Page,
  sink: Arc<Sink>,
  said: Said,
  data: ProfileData,
  over: Over,
  hands: Hands,
  #[cfg(target_os = "macos")]
  known: agent::Known,
  stands: Mutex<Option<view::Stands>>,
  /// Whether the view that shows it has the focus: `None` where no view does.
  focused: Mutex<Option<bool>>,
}

impl PartialEq for WebPage {
  fn eq(&self, other: &Self) -> bool {
    Arc::ptr_eq(&self.0, &other.0)
  }
}

impl WebPage {
  pub fn go(&self, address: &str) {
    self.0.over.clear();
    self.0.page.go(address);
  }

  pub fn back(&self) {
    self.0.over.clear();
    self.0.page.back();
  }

  pub fn forward(&self) {
    self.0.over.clear();
    self.0.page.forward();
  }

  /// Loads the page again, and brings one that crashed back.
  ///
  /// Where a form led to the page, the person is asked over it first whether to send that form again, as in Edge and
  /// Chrome, and unless they say so the page stays as it is. An app may answer itself (`Request::Resend`); where it
  /// does not and no view shows the page, nothing is loaded. After a crash, and for an agent's `page_go`, the address
  /// alone is asked for, with no question.
  pub fn reload(&self) {
    self.0.over.clear();
    self.0.page.reload();
  }

  /// Stops what loads, and a script that never ends.
  pub fn stop(&self) {
    self.0.page.stop();
  }

  pub fn address(&self) -> &Signal<String> {
    &self.0.said.address
  }

  pub fn title(&self) -> &Signal<String> {
    &self.0.said.title
  }

  pub fn loading(&self) -> &Signal<bool> {
    &self.0.said.loading
  }

  pub fn can_go_back(&self) -> &Signal<bool> {
    &self.0.said.back
  }

  pub fn can_go_forward(&self) -> &Signal<bool> {
    &self.0.said.forward
  }

  /// A script closed its window, as a sign-in does once it is done, or an agent the page it opened: whoever shows the
  /// page lets it go. What a script said is of its document alone: with another one it is `false` again.
  pub fn close_wanted(&self) -> &Signal<bool> {
    &self.0.said.close_wanted
  }

  /// Something of the page is to take the whole screen: the app has the page take the window, and the window the
  /// screen.
  pub fn full_screen(&self) -> &Signal<bool> {
    &self.0.said.full_screen
  }

  /// How large it is shown: 1 is as it is made. The person changes it by the wheel with Ctrl, which WebView2 takes by
  /// itself.
  pub fn zoom(&self) -> &Signal<f64> {
    &self.0.said.zoom
  }

  /// For an app's own keys and buttons. WebView2 keeps it between 0.25 and 5.
  pub fn set_zoom(&self, zoom: f64) {
    self.0.page.zoom(zoom);
  }

  /// Whether it is awake, asleep, stuck, crashed, or could not be made. Its view says so, with what to do.
  pub fn life(&self) -> &Signal<Life> {
    &self.0.said.life
  }

  /// How many times the page was made: 1 once it is there, and one more each time it was made anew, in another view. So
  /// it is where the whole browser fell, a load that was to bring the page back was lost, one that could not be made is
  /// tried again, a page takes the window another opens (on macOS), or a script held it (there too). A page that
  /// crashed and came back in its own view has the number it had.
  ///
  /// It has grown before the page goes anywhere in the new view, and so before any script of its document. What was
  /// asked while the page came back is answered there too: an answer that goes by what [`cdp`](Self::cdp) turned on
  /// holds where the number is still the same after it.
  pub fn made(&self) -> &Signal<u64> {
    &self.0.said.made
  }

  /// What the processes that show the page take, in bytes. Pages of one site may be in one process, which is then of
  /// each. Refused on macOS, which does not tell it.
  pub fn memory(&self) -> Pending<u64> {
    self.0.page.memory()
  }

  /// The value of the last expression, a promise's once it is kept. What the script throws is an error.
  pub fn eval(&self, script: &str) -> Pending<serde_json::Value> {
    self.0.page.eval(script)
  }

  /// Any method of the DevTools protocol. WebKit has none: it is refused on macOS.
  ///
  /// A hidden page draws nothing, so what waits for a frame of it (`Page.captureScreenshot`) does not answer until it
  /// is seen, or held awake: [`stay_awake`](Self::stay_awake).
  ///
  /// What it turns on (a domain, a binding, a script for new documents) lasts as long as the view the page is in: other
  /// documents leave it, and a crash the page comes back from in that view. A page made anew has none of it, and
  /// [`made`](Self::made) says so: it is to be asked for again. That is done once the document is there, and its first
  /// scripts may be before it: `PageOptions::start_scripts` run before them in every view.
  pub fn cdp(&self, method: &str, params: serde_json::Value) -> Pending<serde_json::Value> {
    self.0.page.cdp(method, params)
  }

  /// Neither hides nor sleeps until this is dropped, though nobody sees it: it draws, and its timers keep their time.
  /// It holds the page open too.
  pub fn stay_awake(&self) -> StaysAwake {
    self.0.page.stay_awake()
  }

  /// What `PageOptions::journal` has it keep.
  pub fn journal(&self) -> &Journal {
    self.0.page.journal()
  }

  /// What its profile has: its cookies, the storage of any site.
  pub fn data(&self) -> &ProfileData {
    &self.0.data
  }

  /// What the site it is at keeps, read apart from its scripts.
  pub fn storage(&self, area: Area) -> Pending<Items> {
    self.0.page.storage(area)
  }

  /// An item with no value is removed.
  pub fn change_storage(&self, area: Area, changes: impl IntoIterator<Item = (String, Option<String>)>) -> Pending<()> {
    self.0.page.change_storage(area, changes)
  }

  /// Hears an event of the DevTools protocol, in every view the page is made in. A domain sends events once it is
  /// enabled (`Network.enable`), and again after [`made`](Self::made) grew. On macOS nothing is heard.
  pub fn on_cdp(&self, event: &str, told: impl Fn(serde_json::Value) + Send + 'static) {
    self.0.page.on_cdp(event, told);
  }

  /// `Card` where lurq draws from the very textures the page was captured in.
  pub fn frames_way(&self) -> Option<CardFramesWay> {
    self.0.sink.frames_way()
  }

  /// Has the person decide, over the page: what `AgentOptions::by` asks, for one. Where no view shows it, it is
  /// refused.
  pub fn ask(&self, question: Question) {
    if self.0.sink.is_in_a_view() {
      self.0.over.show(Request::Question(question));
    }
  }

  /// Its view has the focus, or has it not, or there is none.
  pub(crate) fn has_focus(&self, has: Option<bool>) {
    *self.0.focused.lock().unwrap() = has;
    self.tells_of_the_focus();
  }

  /// What an agent types goes to a page that has the focus, and one that nothing shows has it always.
  pub(crate) fn tells_of_the_focus(&self) {
    let is_an_agents = self.at_work().with_untracked(|at| *at == AtWork::Agent);
    let has = self.0.focused.lock().unwrap().unwrap_or(true);
    self.0.page.focus(has || is_an_agents);
  }

  pub(crate) fn scale(&self) -> f64 {
    self.0.sink.scale()
  }

  /// A point of the page, as `MenuFor::at` is, in the logical pixels of the window that shows it: where an app opens a
  /// menu of its own.
  pub fn in_window(&self, (x, y): (i32, i32)) -> (f32, f32) {
    let scale = self.0.sink.scale() as f32;
    let shown = self.0.sink.shown_in.lock().unwrap().clone();
    let (left, top) = shown.map_or((0.0, 0.0), |shown| (shown.x, shown.y));
    (left + x as f32 / scale, top + y as f32 / scale)
  }

  /// Watches what comes of what is done from here on: `page.watch()`, then the act, then `settled`.
  pub fn watch(&self) -> Watch {
    self.0.page.watch()
  }

  /// `Enter`, or `a` with `KeyA` for its place on the keyboard.
  pub fn press_key(&self, key: &str, code: &str, modifiers: Modifiers) {
    for down in [true, false] {
      self.0.page.input(Input::Key(Key {
        key: key.to_owned(),
        code: code.to_owned(),
        down,
        modifiers,
      }));
    }
  }

  pub fn frame_stats(&self) -> FrameStats {
    self.0.page.frame_stats()
  }
}

#[derive(Clone)]
struct Said {
  address: Signal<String>,
  title: Signal<String>,
  loading: Signal<bool>,
  back: Signal<bool>,
  forward: Signal<bool>,
  life: Signal<Life>,
  made: Signal<u64>,
  /// An `IDC_*` number.
  cursor: Signal<u32>,
  close_wanted: Signal<bool>,
  /// An agent is done with it, whatever document is in it.
  is_done: Arc<AtomicBool>,
  full_screen: Signal<bool>,
  zoom: Signal<f64>,
  /// How often Tab left the page, and whether it was with Shift the last time.
  leaves: Signal<(u64, bool)>,
  over: Over,
}

/// `set` renders the readers even when the value is equal.
fn tell<T: SignalValue + PartialEq + Clone + Send + Sync + 'static>(signal: &Signal<T>, value: T) {
  if signal.with_untracked(|now| *now != value) {
    signal.set(value);
  }
}

impl Said {
  fn new(address: &str, zoom: f64, over: Over) -> Self {
    Self {
      address: Signal::new(address.to_owned()),
      title: Signal::new(String::new()),
      loading: Signal::new(true),
      back: Signal::new(false),
      forward: Signal::new(false),
      life: Signal::new(Life::Awake),
      made: Signal::new(0),
      cursor: Signal::new(view::ARROW),
      close_wanted: Signal::new(false),
      is_done: Arc::default(),
      full_screen: Signal::new(false),
      zoom: Signal::new(zoom),
      leaves: Signal::new((0, false)),
      over,
    }
  }

  fn hear(&self, event: PageEvent) {
    match event {
      PageEvent::Address(address) => tell(&self.address, address),
      PageEvent::Title(title) => tell(&self.title, title),
      PageEvent::Loading(loading) => {
        if loading {
          self.over.clear();
        }
        tell(&self.loading, loading);
      }
      PageEvent::Ready => self.made.update(|made| *made += 1),
      PageEvent::Document => {
        self.over.begin();
        self.is_open_again();
      }
      PageEvent::History { back, forward } => {
        tell(&self.back, back);
        tell(&self.forward, forward);
      }
      PageEvent::Cursor(cursor) => tell(&self.cursor, cursor),
      PageEvent::CloseWanted => tell(&self.close_wanted, true),
      PageEvent::FullScreen(full) => tell(&self.full_screen, full),
      PageEvent::Zoom(zoom) => tell(&self.zoom, zoom),
      PageEvent::FocusLeaves { back } => self.leaves.update(|leaves| *leaves = (leaves.0 + 1, back)),
      PageEvent::Life(life) => {
        let life = life.into();
        if matches!(life, Life::Crashed(_) | Life::Failed(_)) {
          tell(&self.cursor, view::ARROW);
          tell(&self.full_screen, false);
          self.over.begin();
        }
        tell(&self.life, life);
      }
      _ => {}
    }
  }

  fn is_open_again(&self) {
    let is_done = || self.is_done.load(Ordering::SeqCst);
    if !is_done() {
      tell(&self.close_wanted, false);
      // The agent closed it from another thread meanwhile.
      if is_done() {
        tell(&self.close_wanted, true);
      }
    }
  }
}

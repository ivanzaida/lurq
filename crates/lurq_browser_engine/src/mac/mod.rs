//! The system's WebKit. It lives on the main thread of the app, as AppKit does, so that is the browser's thread here:
//! nothing is done until the app runs its loop of events.

mod agent;
mod alive;
mod asks;
mod capture;
mod coming;
pub(crate) mod data;
mod ears;
mod hand;
mod heard;
mod hosted;
mod keys;
mod loads;
mod makes;
mod menu;
mod plan;
mod pressed;
mod profile;
mod secrets;
mod spoken;
mod stage;
mod traffic;
mod trust;
pub(crate) mod turns;
mod twice;
mod view;
mod wants;
mod world;

use std::{
  cell::{Cell, RefCell},
  collections::{HashMap, HashSet},
  rc::Rc,
  sync::{
    Arc, Mutex,
    atomic::{AtomicU64, Ordering},
  },
};

pub(crate) use capture::Bell;
pub use capture::Picture;
use hosted::OnEvent;
pub(crate) use hosted::{Hosted, close};
use objc2::{MainThreadMarker, available, rc::Retained};
use objc2_app_kit::NSApplication;
use objc2_foundation::NSUUID;
use objc2_web_kit::WKWebsiteDataStore;
use plan::Making;
pub(crate) use plan::{Plan, Way};
pub use spoken::InWindow;
pub(crate) use spoken::Spoken;
use turns::Queue;

use crate::{
  EngineOptions, Error, FrameSink, Journal, Page, PageEvent, PageOptions, Profile, ProfileData,
  data::Lives,
  kept,
  page::{Opened, State},
  pending::ON_THE_BROWSERS_THREAD,
};

pub(crate) type Result<T> = std::result::Result<T, String>;

static ENGINES: AtomicU64 = AtomicU64::new(1);
static PAGES: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
struct Hosts {
  hosts: HashMap<u64, Host>,
  plans: HashMap<u64, Rc<Plan>>,
  /// Those that have a view: one that falls for good has none until it is made again.
  pages: HashMap<u64, Rc<Hosted>>,
}

thread_local! {
  static HOSTS: RefCell<Hosts> = RefCell::default();
  /// The engine whose profile something is being asked of.
  static ASKED: Cell<u64> = const { Cell::new(0) };
}

/// What the pages of one engine share.
pub(crate) struct Host {
  options: EngineOptions,
  stores: HashMap<Profile, Retained<WKWebsiteDataStore>>,
  lives: Arc<Lives>,
  /// The sites whose bad certificate the app allowed.
  trusted: HashSet<String>,
  /// Whether the pages awake will be counted.
  crowded: bool,
}

impl Host {
  pub(crate) fn page(id: u64) -> Option<Rc<Hosted>> {
    HOSTS.with_borrow(|all| all.pages.get(&id).cloned())
  }

  pub(crate) fn plan(id: u64) -> Option<Rc<Plan>> {
    HOSTS.with_borrow(|all| all.plans.get(&id).cloned())
  }

  /// `None` once the engine ended.
  fn with<T>(engine: u64, work: impl FnOnce(&mut Self) -> T) -> Option<T> {
    HOSTS.with_borrow_mut(|all| all.hosts.get_mut(&engine).map(work))
  }

  /// Whether an engine has the store.
  fn has(store: &Retained<WKWebsiteDataStore>) -> bool {
    HOSTS.with_borrow(|all| {
      all
        .hosts
        .values()
        .flat_map(|host| host.stores.values())
        .any(|other| other == store)
    })
  }

  fn pages_of(engine: u64) -> Vec<Rc<Hosted>> {
    HOSTS.with_borrow(|all| {
      let of = |page: &&Rc<Hosted>| page.plan.of.engine == engine;
      all.pages.values().filter(of).cloned().collect()
    })
  }
}

/// Whoever is asked is asked on the main thread.
fn mtm() -> MainThreadMarker {
  MainThreadMarker::new().expect("the browser's work is done on the main thread")
}

#[derive(Clone)]
pub struct Engine(pub(crate) Arc<Thread>);

pub(crate) struct Thread {
  engine: u64,
  pub(crate) lives: Arc<Lives>,
}

impl Thread {
  pub(crate) fn run(&self, work: impl FnOnce() + Send + 'static) -> bool {
    Queue.run(work)
  }
}

impl Drop for Thread {
  fn drop(&mut self) {
    let engine = self.engine;
    self.run(move || {
      let left: Vec<_> = HOSTS.with_borrow(|all| {
        let of = |(id, plan): (&u64, &Rc<Plan>)| (plan.of.engine == engine).then_some(*id);
        all.plans.iter().filter_map(of).collect()
      });
      kept::let_go(|page| left.contains(&page));
      left.into_iter().for_each(close);
      let host = HOSTS.with_borrow_mut(|all| all.hosts.remove(&engine));
      host.into_iter().for_each(profile::leave);
    });
  }
}

impl Engine {
  /// On macOS the browser works on the main thread, once the app runs its loop of events, as lurq's does. An answer is
  /// not to be waited for there (`Error::OwnThread`).
  pub fn start(options: EngineOptions) -> std::result::Result<Self, Error> {
    if !available!(macos = 14.4) {
      return Err(Error::NoBrowser("it needs macOS 14.4".into()));
    }
    let thread = Thread {
      engine: ENGINES.fetch_add(1, Ordering::Relaxed),
      lives: Arc::default(),
    };
    let (engine, lives) = (thread.engine, Arc::clone(&thread.lives));
    if MainThreadMarker::new().is_some() {
      ON_THE_BROWSERS_THREAD.set(true);
    }
    thread.run(move || {
      ON_THE_BROWSERS_THREAD.set(true);
      // A window needs it, and a program with no window of its own may have made none.
      let _ = NSApplication::sharedApplication(mtm());
      let host = Host {
        options,
        stores: HashMap::new(),
        lives,
        trusted: HashSet::new(),
        crowded: false,
      };
      HOSTS.with_borrow_mut(|all| all.hosts.insert(engine, host));
    });
    Ok(Self(Arc::new(thread)))
  }

  /// `on_event` runs on the browser's thread and must not block.
  pub fn open(
    &self,
    address: &str,
    options: PageOptions,
    sink: Arc<dyn FrameSink>,
    on_event: impl Fn(PageEvent) + Send + Sync + 'static,
  ) -> Page {
    self.make(Some(address.to_owned()), options, sink, Arc::new(on_event))
  }

  /// A page that goes nowhere yet, for one that asks for a window: `Opens::In`.
  pub fn blank(
    &self,
    options: PageOptions,
    sink: Arc<dyn FrameSink>,
    on_event: impl Fn(PageEvent) + Send + Sync + 'static,
  ) -> Page {
    self.make(None, options, sink, Arc::new(on_event))
  }

  fn make(
    &self,
    address: Option<String>,
    mut options: PageOptions,
    sink: Arc<dyn FrameSink>,
    on_event: OnEvent,
  ) -> Page {
    options.profile = self.0.lives.now(&options.profile);
    let id = PAGES.fetch_add(1, Ordering::Relaxed);
    let bell = Arc::new(Bell::of(id));
    let page = Page(Arc::new(Opened {
      id,
      thread: Arc::clone(&self.0),
      bell: Arc::clone(&bell),
      state: Arc::new(Mutex::new(State::Opening(Vec::new()))),
      journal: Journal::new(options.journal.clone()),
      secrets: Default::default(),
      held: Arc::default(),
      spoken: Arc::default(),
    }));
    let making = Making {
      id,
      engine: self.0.engine,
      options,
      sink,
      bell,
      on_event,
      journal: page.0.journal.clone(),
      secrets: page.0.secrets.clone(),
      state: Arc::clone(&page.0.state),
      secret: format!("lurq{}", NSUUID::new().UUIDString()),
      held: Arc::clone(&page.0.held),
      spoken: Arc::clone(&page.0.spoken),
    };
    let begin = move || {
      let plan = Plan::new(making, address);
      HOSTS.with_borrow_mut(|all| all.plans.insert(id, Rc::clone(&plan)));
      // A window that a page asks for is made as that page is answered.
      turns::next(move || plan.make_unless_made());
    };
    // The app answers a page that asks for a window from a call of the browser's.
    match MainThreadMarker::new().filter(|_| HOSTS.with_borrow(|all| all.hosts.contains_key(&self.0.engine))) {
      Some(_) => begin(),
      None => drop(self.0.run(begin)),
    }
    page
  }

  /// What a profile has, with no page of it open.
  pub fn data(&self, profile: &Profile) -> ProfileData {
    ProfileData {
      engine: self.clone(),
      profile: self.0.lives.now(profile),
    }
  }

  /// What is asked of a profile is asked of one engine's.
  pub(crate) fn started(&self, work: impl FnOnce() + Send + 'static) {
    let engine = self.0.engine;
    self.0.run(move || {
      ASKED.set(engine);
      work();
    });
  }
}

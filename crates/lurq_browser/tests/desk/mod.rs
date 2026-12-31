//! A page with a view and an agent at its desk, for the tests of what goes on between the two and the app.
#![allow(dead_code)]

#[path = "../../../lurq_browser_engine/tests/common/mod.rs"]
pub mod common;
#[path = "../stage/mod.rs"]
pub mod stage;

use std::{
  pin::pin,
  sync::{Arc, mpsc},
  task::{Context, Poll, Wake, Waker},
  thread::Thread,
  time::{Duration, Instant},
};

use common::{Folder, STARTS, site_with, within};
use lurq::{
  app::{
    App, Tree,
    component::{Component, DevtoolsInspectable},
    ctx::Ctx,
  },
  core::Signal,
  node::Element,
};
use lurq_browser::{
  Browser, EngineOptions, JournalOptions, PageOptions, WebPage, WebView,
  agent::{AgentOptions, Answer, Desk, Tool},
};
use serde_json::{Value, json};
use stage::Stage;

static PAGES: [(&str, &str); 2] = [
  (
    "/",
    "<!doctype html><title>Shop</title><style>body{margin:0}button,input{height:40px}</style>
    <button onmousedown='downs++' onclick=\"said.textContent = 'bought'\">Buy</button>
    <input aria-label=Name id=field><input type=date aria-label=Day>
    <select aria-label=Size><option>Small<option>Large</select>
    <button onclick=\"throw Error('broken')\">Break</button>
    <p id=said>nothing</p><div style=height:4000px></div>
    <button onclick=\"said.textContent = 'far'\">Far</button><script>downs = 0</script>",
  ),
  ("/private", "<!doctype html><title>Letters of Ann</title><p>Dear Ann"),
];

struct Unparks(Thread);

impl Wake for Unparks {
  fn wake(self: Arc<Self>) {
    self.0.unpark();
  }
}

pub fn now<T>(work: impl Future<Output = T>) -> T {
  let waker = Waker::from(Arc::new(Unparks(std::thread::current())));
  let mut work = pin!(work);
  loop {
    match work.as_mut().poll(&mut Context::from_waker(&waker)) {
      Poll::Ready(done) => return done,
      Poll::Pending => std::thread::park(),
    }
  }
}

pub fn options() -> AgentOptions {
  AgentOptions {
    tools: Tool::ALL.to_vec(),
    ..Default::default()
  }
}

pub fn call(desk: &Desk, tool: &str, args: Value) -> Result<Value, String> {
  match now(desk.call(&format!("page_{tool}"), args))? {
    Answer::Json(said) => Ok(said),
    Answer::Picture { data, .. } => Ok(json!({ "picture": data.len() })),
  }
}

/// The number the agent is given for what is so called.
pub fn node(desk: &Desk, name: &str) -> Value {
  let said = call(desk, "read", json!({})).unwrap();
  let text = said["text"].as_str().unwrap();
  let line = text
    .lines()
    .find(|line| line.trim_start().starts_with('[') && line.contains(&format!("\"{name}\"")))
    .unwrap_or_else(|| panic!("{name}: {text}"));
  let number = line.split_once('[').unwrap().1.split_once(']').unwrap().0;
  json!(number.parse::<u64>().unwrap())
}

/// Its fields are let go of in this order: the folder once the browser no longer holds it.
pub struct Shop {
  pub page: WebPage,
  pub site: String,
  _browser: Browser,
  _folder: Folder,
}

impl Shop {
  pub fn new(name: &str) -> Self {
    let folder = Folder::new(name);
    let browser = Browser::start(EngineOptions {
      folder: folder.0.clone(),
      ..Default::default()
    })
    .unwrap();
    let site = site_with(&PAGES);
    let page = browser.open(
      &site,
      PageOptions {
        journal: JournalOptions::all(),
        ..Default::default()
      },
    );
    let shop = Self {
      page,
      site,
      _browser: browser,
      _folder: folder,
    };
    let is_there = || !shop.page.loading().get_untracked() && shop.page.title().get_untracked() == "Shop";
    assert!(within(STARTS.as_millis() as u64, is_there), "the page loads");
    shop
  }

  /// The page is an app's own on each.
  pub fn desk(&self, options: AgentOptions) -> Desk {
    let desk = Desk::new(options);
    desk.put(&self.page);
    desk
  }

  pub fn eval(&self, script: &str) -> Value {
    self.page.eval(script).wait().unwrap()
  }

  pub fn stage(&self) -> (Stage, Signal<Option<WebPage>>) {
    let shown = Signal::new(Some(self.page.clone()));
    let (mut app, mut tree) = (App::new(), Tree::new());
    tree.mount_root::<Root>(&mut app, Shown(shown.clone()));
    let mut stage = Stage::new(app, tree);
    stage.until("the page is seen", |_| {
      (self.page.eval("[innerWidth, innerHeight]").wait() == Ok(json!([1280, 760]))).then_some(())
    });
    (stage, shown)
  }
}

#[derive(Clone)]
struct Shown(Signal<Option<WebPage>>);

impl PartialEq for Shown {
  fn eq(&self, other: &Self) -> bool {
    self.0.id() == other.0.id()
  }
}

impl DevtoolsInspectable for Shown {}

struct Root;

impl Component for Root {
  type Props = Shown;

  fn create(_ctx: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let page = ctx.props::<Shown>().0.get();
    lurq::components::Row::new()
      .size(1280.0, 760.0)
      .with_children(page.map(|page| Element::from(WebView::new(&page))))
  }
}

/// What comes of work on another thread, while the window lives on.
pub struct Meanwhile<T>(mpsc::Receiver<(T, Instant)>);

pub fn meanwhile<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Meanwhile<T> {
  let (told, says) = mpsc::channel();
  std::thread::spawn(move || {
    let done = work();
    let _ = told.send((done, Instant::now()));
  });
  Meanwhile(says)
}

pub fn calls(desk: &Desk, tool: &'static str, args: Value) -> Meanwhile<Result<Value, String>> {
  let desk = desk.clone();
  meanwhile(move || call(&desk, tool, args))
}

impl<T> Meanwhile<T> {
  pub fn came(&self, stage: &mut Stage) -> (T, Instant) {
    stage.until("the tool answers", |_| self.0.try_recv().ok())
  }

  pub fn wait(&self, limit: Duration) -> T {
    self.0.recv_timeout(limit).expect("no answer in time").0
  }

  pub fn is_waiting(&self) -> bool {
    matches!(self.0.try_recv(), Err(mpsc::TryRecvError::Empty))
  }
}

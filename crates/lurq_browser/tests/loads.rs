//! A page that is loaded again, and one that another takes the place of. No window is seen.
#![cfg(any(windows, target_os = "macos"))]
#![cfg_attr(target_os = "macos", allow(dead_code, reason = "run by `mac/main.rs`"))]

#[path = "../../lurq_browser_engine/tests/common/mod.rs"]
mod common;
mod stage;

use std::{
  io::{Read, Write},
  net::TcpListener,
  pin::pin,
  sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
    mpsc,
  },
  task::{Context, Poll, Wake, Waker},
  thread::Thread,
  time::{Duration, Instant},
};

use common::{Folder, site_with, within};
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
  Browser, EngineOptions, PageOptions, Request, WebPage, WebView,
  agent::{AgentOptions, Answer, Desk, Tool},
};
use serde_json::{Value, json};
use stage::Stage;

struct Unparks(Thread);

impl Wake for Unparks {
  fn wake(self: Arc<Self>) {
    self.0.unpark();
  }
}

fn now<T>(work: impl Future<Output = T>) -> T {
  let waker = Waker::from(Arc::new(Unparks(std::thread::current())));
  let mut work = pin!(work);
  loop {
    match work.as_mut().poll(&mut Context::from_waker(&waker)) {
      Poll::Ready(done) => return done,
      Poll::Pending => std::thread::park(),
    }
  }
}

fn browser(name: &str) -> (Folder, Browser) {
  let folder = Folder::new(name);
  let browser = Browser::start(EngineOptions {
    folder: folder.0.clone(),
    ..Default::default()
  });
  (folder, browser.unwrap())
}

fn call(desk: &Desk, tool: &str, args: Value) -> Value {
  match now(desk.call(&format!("page_{tool}"), args)).unwrap() {
    Answer::Json(said) => said,
    picture => panic!("{picture:?}"),
  }
}

/// A site with a form, and how it was asked for what the form gives, each time. "/moved" sends the form on there.
fn shop() -> (String, Arc<Mutex<Vec<String>>>) {
  let listener = TcpListener::bind("127.0.0.1:0").unwrap();
  let address = format!("http://{}/", listener.local_addr().unwrap());
  let asked = Arc::new(Mutex::new(Vec::new()));
  let log = Arc::clone(&asked);
  std::thread::spawn(move || {
    for mut stream in listener.incoming().flatten() {
      let log = Arc::clone(&log);
      std::thread::spawn(move || {
        let mut request = [0; 4096];
        let read = stream.read(&mut request).unwrap_or(0);
        let request = String::from_utf8_lossy(&request[..read]).into_owned();
        let method = request.split(' ').next().unwrap_or_default();
        if request.contains(" /moved ") {
          let _ = write!(
            stream,
            "HTTP/1.1 307 Temporary Redirect\r\nLocation: /order\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
          );
          return;
        }
        let body = if request.contains(" /order") {
          log.lock().unwrap().push(method.to_owned());
          if request.contains("?late") {
            std::thread::sleep(Duration::from_millis(3000));
          }
          format!("<title>Order</title>{method}")
        } else {
          "<title>Shop</title><form method=post action=/order><button>Send</button></form>".to_owned()
        };
        let _ = write!(
          stream,
          "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
          body.len()
        );
      });
    }
  });
  (address, asked)
}

#[cfg_attr(windows, test)]
pub fn an_agent_that_loads_a_page_again_sends_no_form() {
  let (_folder, browser) = browser("loads-form");
  let (site, asked) = shop();
  let desk = Desk::new(AgentOptions {
    tools: Tool::ALL.to_vec(),
    ..Default::default()
  });
  let options = PageOptions {
    on_request: Arc::new(|request| match request {
      Request::Resend { reply, .. } => {
        reply.allow();
        None
      }
      other => Some(other),
    }),
    ..Default::default()
  };
  let page = browser.open(&site, options);
  desk.put(&page);
  let sends_to = |action: &str| {
    call(&desk, "go", json!({ "address": site }));
    let sends = format!("document.forms[0].action = '{action}'; document.forms[0].submit()");
    page.eval(&sends).wait().unwrap();
    assert!(within(10_000, || page.title().get_untracked() == "Order"));
    call(&desk, "wait", json!({}));
    assert_eq!(std::mem::take(&mut *asked.lock().unwrap()), ["POST"]);
  };
  let sends = || sends_to("/order");
  let reloads = || {
    page.eval("document.body.innerText = 'old'; 1").wait().unwrap();
    call(&desk, "go", json!({ "address": "reload" }));
    let text = page.eval("document.body.innerText").wait().unwrap();
    (text, std::mem::take(&mut *asked.lock().unwrap()))
  };
  let by_address = || (json!("GET"), vec!["GET".to_owned()]);
  sends();
  assert_eq!(reloads(), by_address());
  assert_eq!(reloads(), by_address(), "and once more");

  sends();
  page.eval("location.hash = 'there'").wait().unwrap();
  assert_eq!(reloads(), by_address(), "from a place in it");

  sends_to("/moved");
  assert_eq!(reloads(), by_address(), "led on with the form");

  // The app loads it again, and the browser forgets that a form led to it.
  sends();
  page.eval("document.title = 'old'").wait().unwrap();
  assert!(within(5000, || page.title().get_untracked() == "old"));
  page.reload();
  assert!(within(10_000, || page.title().get_untracked() == "Order"));
  call(&desk, "wait", json!({}));
  assert_eq!(std::mem::take(&mut *asked.lock().unwrap()), ["POST"], "the app's own");
  assert_eq!(reloads(), by_address(), "after the app's");
}

#[derive(Clone)]
struct Shown(WebPage, Signal<bool>);

impl PartialEq for Shown {
  fn eq(&self, other: &Self) -> bool {
    self.0 == other.0
  }
}

impl DevtoolsInspectable for Shown {}

struct Shows;

impl Component for Shows {
  type Props = Shown;

  fn create(_ctx: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let Shown(page, is_there) = ctx.props::<Shown>().clone();
    let view = is_there.get().then(|| Element::from(WebView::new(&page)));
    lurq::components::Row::new().size(1280.0, 760.0).with_children(view)
  }
}

#[cfg_attr(windows, test)]
pub fn a_person_is_asked_whether_a_form_is_sent_again() {
  const ASKS: &str = "Send the form again?";
  let (_folder, browser) = browser("loads-again");
  let (site, asked) = shop();
  let took = || std::mem::take(&mut *asked.lock().unwrap());
  let page = browser.open(&site, PageOptions::default());
  let is_there = Signal::new(true);
  let (mut app, mut tree) = (App::new(), Tree::new());
  tree.mount_root::<Shows>(&mut app, Shown(page.clone(), is_there.clone()));
  let mut stage = Stage::new(app, tree);
  let is_at = |stage: &mut Stage, title: &str| {
    let from = Instant::now();
    while page.title().get_untracked() != title || page.loading().get_untracked() {
      assert!(from.elapsed() < common::STARTS, "{title}");
      stage.pass();
      std::thread::sleep(Duration::from_millis(20));
    }
  };
  let ages = |stage: &mut Stage| {
    page.eval("document.title = 'old'").wait().unwrap();
    is_at(stage, "old");
  };
  is_at(&mut stage, "Shop");
  page.eval("document.forms[0].submit()").wait().unwrap();
  is_at(&mut stage, "Order");
  assert_eq!(took(), ["POST"]);

  ages(&mut stage);
  page.reload();
  stage.until("it asks", |stage| stage.says(ASKS));
  stage.press_what_says("Cancel");
  stage.until("it is gone", |stage| stage.says(ASKS).is_none().then_some(()));
  is_at(&mut stage, "old");
  assert_eq!(took(), [""; 0], "sent though it was refused");

  page.reload();
  stage.press_what_says("Send again");
  is_at(&mut stage, "Order");
  assert_eq!(took(), ["POST"]);

  // Nobody can be asked.
  ages(&mut stage);
  is_there.set(false);
  stage.pass();
  page.reload();
  std::thread::sleep(Duration::from_millis(700));
  is_at(&mut stage, "old");
  assert_eq!(took(), [""; 0], "sent with nobody asked");
}

/// The browser begins the first load of a window again, with the form it was opened by.
#[cfg_attr(windows, test)]
pub fn an_agent_sends_no_form_again_before_its_answer_came() {
  let (_folder, browser) = browser("loads-late");
  let (site, asked) = shop();
  let desk = Desk::new(AgentOptions::default());
  let (opens, puts) = (browser.clone(), desk.clone());
  let (gives, windows) = mpsc::channel();
  let options = PageOptions {
    on_request: Arc::new(move |request| match request {
      Request::Window { reply, .. } => {
        let window = opens.blank(PageOptions::default());
        reply.give((&window).into());
        puts.put(&window);
        gives.send(window).unwrap();
        None
      }
      other => Some(other),
    }),
    ..Default::default()
  };
  let page = browser.open(&site, options);
  assert!(within(60_000, || page.title().get_untracked() == "Shop"));
  let sends = "Object.assign(document.forms[0], { target: '_blank', action: '/order?late' }).submit()";
  page.eval(sends).wait().unwrap();
  assert!(within(10_000, || asked.lock().unwrap().len() == 1));
  let window = windows.recv().unwrap();
  let number = desk.number_of(&window).unwrap();
  call(&desk, "go", json!({ "page": number, "address": "reload" }));
  let posts = asked.lock().unwrap().iter().filter(|method| *method == "POST").count();
  assert_eq!(posts, 1);
}

static ENDS: [(&str, &str); 3] = [
  ("/", "<title>First</title><iframe src=/within></iframe>"),
  ("/within", "within"),
  ("/next", "<title>Next</title>"),
];

fn closes(page: &WebPage) {
  page.eval("close(); 1").wait().unwrap();
  assert!(within(3000, || page.close_wanted().get_untracked()));
}

/// Counts how often a page wants to be closed, as an app hears of it.
#[derive(Clone)]
struct Follows(WebPage, Arc<AtomicUsize>);

impl PartialEq for Follows {
  fn eq(&self, other: &Self) -> bool {
    self.0 == other.0
  }
}

impl DevtoolsInspectable for Follows {}

struct Follower;

impl Component for Follower {
  type Props = Follows;

  fn create(ctx: &mut Ctx) -> Self {
    let Follows(page, heard) = ctx.props::<Follows>().clone();
    ctx.watch(page.close_wanted(), move |wanted| {
      heard.fetch_add(usize::from(*wanted), Ordering::Relaxed);
    });
    Self
  }

  fn render(&self, _ctx: &mut Ctx) -> impl Into<Element> {
    lurq::components::Row::new()
  }
}

#[cfg_attr(windows, test)]
pub fn another_document_has_not_asked_to_be_closed() {
  let (_folder, browser) = browser("loads-close");
  let site = site_with(&ENDS);
  // A script may close a window that one opened, however far it went since. Of others only one that went nowhere.
  let (opens, (gives, windows)) = (browser.clone(), mpsc::channel());
  let options = PageOptions {
    on_request: Arc::new(move |request| match request {
      Request::Window { reply, .. } => {
        let window = opens.blank(PageOptions::default());
        reply.give((&window).into());
        gives.send(window).unwrap();
        None
      }
      other => Some(other),
    }),
    ..Default::default()
  };
  let opener = browser.open(&site, options);
  assert!(within(60_000, || opener.title().get_untracked() == "First"));
  opener.eval("open('/'); 1").wait().unwrap();
  let page = windows.recv_timeout(Duration::from_secs(15)).unwrap();
  assert!(within(60_000, || page.title().get_untracked() == "First"));
  assert!(within(10_000, || !page.loading().get_untracked()));
  let heard = Arc::new(AtomicUsize::new(0));
  let (mut app, mut tree) = (App::new(), Tree::new());
  tree.mount_root::<Follower>(&mut app, Follows(page.clone(), Arc::clone(&heard)));
  closes(&page);

  // It is the same document still, whatever goes on in it.
  let within_it = "location.hash = 'there'; history.pushState(null, '', '/pushed'); \
                   new Promise(is => { const frame = document.querySelector('iframe'); frame.onload = is; \
                   frame.src = '/within?again' }).then(() => 1)";
  page.eval(within_it).wait().unwrap();
  std::thread::sleep(Duration::from_millis(300));
  assert!(
    page.close_wanted().get_untracked(),
    "it was forgotten within the document"
  );

  page.go(&format!("{site}next"));
  assert!(within(10_000, || page.title().get_untracked() == "Next"));
  assert!(!page.close_wanted().get_untracked());
  closes(&page);
  assert_eq!(heard.load(Ordering::Relaxed), 2);
}

/// Whoever shows it may be told a while after, and the page loads on meanwhile.
#[cfg_attr(windows, test)]
pub fn a_page_an_agent_closed_stays_so() {
  let (_folder, browser) = browser("loads-closed");
  let desk = Desk::new(AgentOptions {
    opens: Some(Arc::new(move |wanted| {
      wanted.reply.give(browser.open(&wanted.address, PageOptions::default()));
    })),
    ..Default::default()
  });
  let site = site_with(&ENDS);
  let opened = call(&desk, "open", json!({ "address": site }));
  let page = desk.pages().remove(0).1;
  call(&desk, "close", json!({ "page": opened["page"] }));
  assert!(page.close_wanted().get_untracked());
  page.go(&format!("{site}next"));
  assert!(within(10_000, || page.title().get_untracked() == "Next"));
  assert!(page.close_wanted().get_untracked());
}

#[cfg_attr(windows, test)]
pub fn an_agents_press_counts_as_a_persons() {
  static PAGES: [(&str, &str); 1] = [("/", "<title>First</title><a href=/pressed>Press</a>")];
  let (_folder, browser) = browser("loads-press");
  let site = site_with(&PAGES);
  let (told, heard) = mpsc::channel();
  let options = PageOptions {
    on_request: Arc::new(move |request| {
      if let Request::Navigate { address, by_person, .. } = &request {
        told.send((address.clone(), *by_person)).unwrap();
      }
      Some(request)
    }),
    ..Default::default()
  };
  let page = browser.open(&format!("{site}else"), options);
  let desk = Desk::new(AgentOptions::default());
  desk.put(&page);
  call(&desk, "wait", json!({}));
  heard.try_iter().for_each(drop);
  call(&desk, "go", json!({ "address": site }));
  assert_eq!(heard.try_iter().collect::<Vec<_>>(), [(site.clone(), false)]);
  let read = call(&desk, "read", json!({}))["text"].as_str().unwrap().to_owned();
  let link = read.lines().find(|line| line.contains("\"Press\"")).unwrap();
  let number = link.split_once('[').unwrap().1.split_once(']').unwrap().0;
  call(&desk, "click", json!({ "node": number.parse::<u64>().unwrap() }));
  assert_eq!(heard.try_iter().collect::<Vec<_>>(), [(format!("{site}pressed"), true)]);
}

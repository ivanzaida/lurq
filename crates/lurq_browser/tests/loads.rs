//! A page that is loaded again, and one that another takes the place of. No window is seen.
#![cfg(any(windows, target_os = "macos"))]
#![cfg_attr(target_os = "macos", allow(dead_code, reason = "run by `mac/main.rs`"))]

#[path = "../../lurq_browser_engine/tests/common/mod.rs"]
mod common;

use std::{
  io::{Read, Write},
  net::TcpListener,
  pin::pin,
  sync::{Arc, Mutex, mpsc},
  task::{Context, Poll, Wake, Waker},
  thread::Thread,
  time::Duration,
};

use common::{Folder, within};
use lurq_browser::{
  Browser, EngineOptions, PageOptions, Request,
  agent::{AgentOptions, Answer, Desk, Tool},
};
use serde_json::{Value, json};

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

/// A site with a form, and how it was asked for what the form gives, each time.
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
  let page = browser.open(&site, PageOptions::default());
  desk.put(&page);
  let sends = || {
    call(&desk, "go", json!({ "address": site }));
    page.eval("document.forms[0].submit()").wait().unwrap();
    assert!(within(10_000, || page.title().get_untracked() == "Order"));
    call(&desk, "wait", json!({}));
    assert_eq!(std::mem::take(&mut *asked.lock().unwrap()), ["POST"]);
  };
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

  if cfg!(windows) {
    sends();
    page.eval("location.hash = 'there'").wait().unwrap();
    assert_eq!(reloads(), by_address(), "from a place in it");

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

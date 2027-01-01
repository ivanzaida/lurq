#![allow(dead_code)]

#[cfg(target_os = "macos")]
#[path = "mac.rs"]
mod sys;
#[cfg(windows)]
#[path = "win.rs"]
mod sys;

use std::{
  io::{Read, Write},
  net::TcpListener,
  path::PathBuf,
  sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
    mpsc,
  },
  time::{Duration, Instant},
};

use lurq_browser_engine::{
  Button, Engine, EngineOptions, Frame, FrameSink, Input, Key, Life, Modifiers, Mouse, Page, PageEvent, PageOptions,
  Request,
};
use serde_json::Value;
#[allow(unused_imports, reason = "each test program has its own needs")]
pub use sys::*;

pub struct Nowhere;

impl FrameSink for Nowhere {
  fn size(&self) -> Option<(u32, u32)> {
    None
  }

  fn scale(&self) -> f64 {
    1.0
  }

  #[cfg(windows)]
  fn adapter(&self) -> Option<(u32, i32)> {
    None
  }

  fn show(&self, _frame: Frame) {}
}

/// A site that sets a cookie that lasts and is hidden from scripts, and one for the session.
pub fn site() -> String {
  site_with(&[])
}

/// The same with pages of its own, by their paths.
pub fn site_with(pages: &'static [(&'static str, &'static str)]) -> String {
  let listener = TcpListener::bind("127.0.0.1:0").unwrap();
  let address = format!("http://{}/", listener.local_addr().unwrap());
  let posts = Arc::new(AtomicUsize::new(0));
  std::thread::spawn(move || {
    for stream in listener.incoming().flatten() {
      let posts = Arc::clone(&posts);
      std::thread::spawn(move || {
        let mut stream = stream;
        let mut asked = [0; 4096];
        let read = stream.read(&mut asked).unwrap_or(0);
        if asked[..read].starts_with(b"GET /file ") {
          let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=notes.bin\r\n\
             Content-Length: 5\r\nConnection: close\r\n\r\nbytes"
          );
          return;
        }
        let path = String::from_utf8_lossy(&asked[..read])
          .split([' ', '?'])
          .nth(1)
          .unwrap_or_default()
          .to_owned();
        let method = asked.split(|byte| *byte == b' ').next().unwrap_or_default();
        let method = String::from_utf8_lossy(method);
        if method == "POST" {
          posts.fetch_add(1, Ordering::Relaxed);
        }
        // "/posts" says how many forms were sent to the site.
        let said = match &*path {
          "/posts" => Some(posts.load(Ordering::Relaxed).to_string()),
          "/method" => Some(method.to_string()),
          "/own" if method == "GET" => Some(method.to_string()),
          _ => None,
        };
        if let Some(said) = said {
          let _ = write!(
            stream,
            "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{said}",
            said.len()
          );
          return;
        }
        // "/to-there" leads on to "/there", and so does "/307-there" by that status. "%23" is the "#" of a place.
        // "/own" leads from a form on to itself.
        let led = match path.trim_start_matches('/').split_once('-') {
          _ if path == "/own" => Some(("303", "own")),
          Some(("to", there)) => Some(("302", there)),
          led => led.filter(|(how, _)| ["301", "302", "303", "307", "308"].contains(how)),
        };
        if let Some((how, there)) = led {
          let there = there.replace("%23", "#");
          let _ = write!(
            stream,
            "HTTP/1.1 {how} Elsewhere\r\nLocation: /{there}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
          );
          return;
        }
        // "/after-700" answers so many milliseconds late.
        if let Some(late) = path.strip_prefix("/after-").and_then(|late| late.parse().ok()) {
          std::thread::sleep(Duration::from_millis(late));
        }
        let body = pages.iter().find(|(at, _)| *at == path).map_or("ok", |(_, body)| *body);
        // "person:word"
        if path == "/secret" && !String::from_utf8_lossy(&asked[..read]).contains("Basic cGVyc29uOndvcmQ=") {
          let _ = write!(
            stream,
            "HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"Staff\"\r\nContent-Type: text/html\r\n\
             Content-Length: 2\r\nConnection: close\r\n\r\nno"
          );
          return;
        }
        let sets = if asked[..read].starts_with(b"GET /in ") {
          "Set-Cookie: lasts=yes; Max-Age=86400; HttpOnly\r\nSet-Cookie: session=yes\r\n"
        } else {
          ""
        };
        let _ = write!(
          stream,
          "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\n{sets}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
          body.len()
        );
      });
    }
  });
  address
}

pub fn start(folder: &Folder) -> Engine {
  Engine::start(EngineOptions {
    folder: folder.0.clone(),
    ..Default::default()
  })
  .unwrap()
}

pub fn open_with(engine: &Engine, address: &str, options: PageOptions) -> (Page, mpsc::Receiver<PageEvent>) {
  open_on(engine, address, options, Arc::new(Nowhere))
}

pub fn open_on(
  engine: &Engine,
  address: &str,
  options: PageOptions,
  sink: Arc<dyn FrameSink>,
) -> (Page, mpsc::Receiver<PageEvent>) {
  let (told, heard) = mpsc::channel();
  let page = engine.open(address, options, sink, move |event| drop(told.send(event)));
  loaded(&heard);
  (page, heard)
}

pub fn mouse(page: &Page, (x, y): (i32, i32), held: Option<Button>, what: Mouse) {
  page.input(Input::Mouse {
    x,
    y,
    held,
    modifiers: Modifiers::default(),
    what,
  });
}

pub fn press_with(page: &Page, at: (i32, i32), button: Button) {
  mouse(page, at, None, Mouse::Move);
  mouse(page, at, Some(button), Mouse::Down { button, double: false });
  mouse(page, at, None, Mouse::Up { button });
}

/// A page just begun takes a moment to be led the pointer, and a frame of another process more.
pub fn press_until<T>(page: &Page, (x, y): (i32, i32), came: impl Fn() -> Option<T>) -> T {
  let pressed = std::iter::repeat_with(|| {
    press_with(page, (x, y), Button::Left);
    came()
  });
  pressed.take(20).flatten().next().expect("nothing came of a press")
}

/// How long a browser may take to start: GitHub's machine has needed 14 seconds.
pub const STARTS: Duration = Duration::from_secs(60);

pub fn loaded(heard: &mpsc::Receiver<PageEvent>) {
  loop {
    match heard.recv_timeout(STARTS).unwrap() {
      PageEvent::Loading(false) => return,
      PageEvent::Life(Life::Failed(why)) => panic!("{why}"),
      _ => {}
    }
  }
}

/// What the page says, once its document is read: one that has only begun has no body.
pub const TEXT: &str = "new Promise(is => document.readyState === 'loading'
  ? addEventListener('DOMContentLoaded', is) : is()).then(() => document.body.innerText)";

#[track_caller]
pub fn eval(page: &Page, script: &str) -> Value {
  page.eval(script).wait().unwrap()
}

pub struct Folder(pub PathBuf);

impl Folder {
  pub fn new(name: &str) -> Self {
    sys::ready();
    Self(std::env::temp_dir().join(format!("lurq-browser-test-{name}-{}", std::process::id())))
  }
}

impl Drop for Folder {
  fn drop(&mut self) {
    // The browser holds the folder after it is closed, for some seconds on a machine that is busy. One that never lets
    // go of it has not ended.
    let from = Instant::now();
    while self.0.exists() && std::fs::remove_dir_all(&self.0).is_err() {
      if from.elapsed() > Duration::from_secs(60) {
        assert!(std::thread::panicking(), "the browser lives on in {:?}", self.0);
        return;
      }
      std::thread::sleep(Duration::from_millis(100));
    }
  }
}

pub fn answering(answer: impl Fn(Request) + Send + Sync + 'static) -> PageOptions {
  PageOptions {
    on_request: Arc::new(move |request| {
      answer(request);
      None
    }),
    ..Default::default()
  }
}

pub fn within(limit: u64, what: impl Fn() -> bool) -> bool {
  let from = Instant::now();
  while from.elapsed() < Duration::from_millis(limit) {
    if what() {
      return true;
    }
    std::thread::sleep(Duration::from_millis(20));
  }
  false
}

/// `command` is Ctrl, and Cmd on macOS.
pub fn key(page: &Page, key: &str, code: &str, command: bool) {
  for down in [true, false] {
    page.input(Input::Key(Key {
      key: key.into(),
      code: code.into(),
      down,
      modifiers: if command { COMMAND } else { Modifiers::default() },
    }));
  }
}

/// A page shown at a place on the screen, at a scale.
pub struct Placed(pub Mutex<(i32, i32)>, pub f64);

impl FrameSink for Placed {
  fn size(&self) -> Option<(u32, u32)> {
    Some((1280, 720))
  }

  fn scale(&self) -> f64 {
    self.1
  }

  #[cfg(windows)]
  fn adapter(&self) -> Option<(u32, i32)> {
    None
  }

  fn show(&self, _frame: Frame) {}

  fn place(&self) -> Option<(i32, i32)> {
    Some(*self.0.lock().unwrap())
  }
}

/// As on a screen of 150%.
pub fn open_scaled(engine: &Engine, address: &str, options: PageOptions) -> (Page, mpsc::Receiver<PageEvent>) {
  let (page, events) = open_on(engine, address, options, Arc::new(Placed(Mutex::new((0, 0)), 1.5)));
  page.look();
  assert!(within(3000, || eval(&page, "devicePixelRatio") == 1.5));
  (page, events)
}

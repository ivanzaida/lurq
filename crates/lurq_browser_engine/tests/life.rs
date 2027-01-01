//! Needs the machine's WebView2 or WebKit. No window is seen.
#![cfg(any(windows, target_os = "macos"))]
#![cfg_attr(target_os = "macos", allow(dead_code, reason = "run by `mac/main.rs`"))]

mod common;

use std::{
  sync::{Arc, Mutex, mpsc},
  time::{Duration, Instant},
};

use common::{
  FALLS, Folder, Nowhere, TEXT, answering, crash, eval, kill_browser, loaded, open_on, open_with, press_with, site,
  site_with, start, within,
};
use lurq_browser_engine::{
  Button, Cookie, Crash, Engine, EngineOptions, Error, Frame, FrameSink, JournalOptions, Life, Page, PageEvent,
  PageOptions, Part, Profile, Request, Revive, Unseen, What,
};
#[cfg(windows)]
use serde_json::Value;
use serde_json::json;

type Heard = mpsc::Receiver<PageEvent>;

fn lives(heard: &Heard) -> Vec<Life> {
  let lives = heard.try_iter().filter_map(|event| match event {
    PageEvent::Life(life) => Some(life),
    _ => None,
  });
  lives.collect()
}

/// What the page became first, of what `is` it.
fn until(heard: &Heard, limit: u64, is: impl Fn(&Life) -> bool) -> Life {
  let from = Instant::now();
  loop {
    let left = Duration::from_millis(limit).saturating_sub(from.elapsed());
    match heard.recv_timeout(left).expect("the page did not become so") {
      PageEvent::Life(life) if is(&life) => return life,
      _ => {}
    }
  }
}

fn never() -> PageOptions {
  PageOptions {
    revive: Revive::NEVER,
    ..Default::default()
  }
}

#[cfg_attr(windows, test)]
pub fn a_page_that_crashed_is_loaded_again_and_answers_what_it_owed() {
  let folder = Folder::new("crash");
  let engine = start(&folder);
  let options = PageOptions {
    journal: JournalOptions::all(),
    start_scripts: vec!["window.began = true".into()],
    ..Default::default()
  };
  let (page, heard) = open_with(&engine, &format!("{}first", site()), options);
  eval(&page, "history.pushState(null, '', '/second'); window.old = true");
  let owed = page.eval("new Promise(() => {})");
  lives(&heard);
  crash(&page);
  assert_eq!(owed.wait(), Err(Error::Crashed));
  // Asked while the page is not there, it is answered by the new one.
  let said = eval(
    &page,
    "[location.pathname, window.old ?? null, window.began, history.length, document.hasFocus()]",
  );
  assert_eq!(said, json!(["/second", null, true, 2, true]));
  assert_eq!(lives(&heard), [Life::Awake]);
  eval(&page, "console.log('after')");
  let entries = page.journal().since(0).entries;
  let crashed = entries.iter().find_map(|entry| match entry.what {
    What::Crashed(crash) => Some(crash),
    _ => None,
  });
  let crashed = crashed.unwrap();
  assert_eq!((crashed.of, crashed.why), (Part::Page, FALLS.1));
  let heard_after =
    |entry: &&lurq_browser_engine::Entry| matches!(&entry.what, What::Console { text, .. } if text == "after");
  assert_eq!(entries.iter().filter(heard_after).count(), 1);
}

#[cfg_attr(windows, test)]
pub fn a_form_is_not_sent_again_by_a_crash() {
  static PAGES: [(&str, &str); 2] = [
    ("/form", "<form method=post action=/method><button>send</button></form>"),
    (
      "/form-led",
      "<form method=post action=/307-method><button>send</button></form>",
    ),
  ];
  let folder = Folder::new("form");
  let engine = start(&folder);
  let site = site_with(&PAGES);
  for form in ["form", "form-led"] {
    let (page, _heard) = open_with(&engine, &format!("{site}{form}"), PageOptions::default());
    eval(&page, "document.forms[0].submit()");
    let is_sent = || eval(&page, "document.body?.innerText ?? null") == "POST";
    assert!(within(5000, is_sent), "{form}");
    crash(&page);
    assert_eq!(eval(&page, TEXT), "GET", "{form}");
  }
}

/// A place in the page is an entry of the history of its own, and has the form with it.
#[cfg_attr(windows, test)]
pub fn a_form_is_not_sent_again_from_a_place_in_the_page_it_led_to() {
  static PAGES: [(&str, &str); 1] = [("/form", "<form method=post action=/method><button>send</button></form>")];
  let folder = Folder::new("form-place");
  let engine = start(&folder);
  let (page, _heard) = open_with(&engine, &format!("{}form", site_with(&PAGES)), PageOptions::default());
  eval(&page, "document.forms[0].submit()");
  assert!(within(5000, || eval(&page, "document.body?.innerText ?? null") == "POST"));
  for place in ["there", "further"] {
    eval(&page, &format!("location.hash = '{place}'"));
    crash(&page);
    assert_eq!(eval(&page, TEXT), "GET", "{place}");
    assert_eq!(eval(&page, "location.hash"), format!("#{place}"));
  }
}

/// Of what was loaded again the browser no longer says that a form led to it.
#[cfg_attr(windows, test)]
pub fn a_form_is_not_sent_again_by_a_crash_after_the_page_was_loaded_again() {
  static PAGES: [(&str, &str); 1] = [("/form", "<form method=post action=/method><button>send</button></form>")];
  let folder = Folder::new("form-again");
  let engine = start(&folder);
  let options = answering(|request| match request {
    Request::Resend { reply, .. } => reply.allow(),
    other => other.by_default(),
  });
  let (page, heard) = open_with(&engine, &format!("{}form", site_with(&PAGES)), options);
  eval(&page, "document.forms[0].submit()");
  assert!(within(5000, || eval(&page, "document.body?.innerText ?? null") == "POST"));
  loaded(&heard);
  page.reload();
  loaded(&heard);
  assert_eq!(eval(&page, TEXT), "POST");
  crash(&page);
  assert_eq!(eval(&page, TEXT), "GET");
}

/// A browser brings each frame of a page back from its history too, with the form that led to it.
#[cfg_attr(windows, test)]
pub fn a_form_sent_in_a_frame_is_not_sent_again() {
  static PAGES: [(&str, &str); 2] = [
    ("/shop", "<iframe src=/form></iframe>"),
    ("/form", "<form method=post action='/method#in'>send</form>"),
  ];
  const WITHIN: &str = "frames[0]?.document.readyState === 'complete'
    ? frames[0].document.body.innerText + frames[0].location.hash : ''";
  // A page of the browser's own, which WebView2 may have there, lets nobody look into it.
  const IS_ANEW: &str = "location.pathname === '/shop' && document.readyState === 'complete'
    && (() => { try { return !frames[0].old } catch { return true } })()";
  let folder = Folder::new("form-frame");
  let engine = start(&folder);
  let site = site_with(&PAGES);
  let ways = ["crashed", "gone back to", "gone back in", "gone on in"];
  for (before, way) in ways.into_iter().enumerate() {
    let (page, heard) = open_with(&engine, &format!("{site}shop"), PageOptions::default());
    let is_within = |text: &str| assert!(within(10_000, || eval(&page, WITHIN) == text), "{way}: {text}");
    let goes = |there: &str| eval(&page, &format!("frames[0].location = '{there}'; 1"));
    is_within("send");
    let leads_to_itself = way == "gone on in";
    if leads_to_itself {
      goes("/method");
      is_within("GET");
      eval(&page, "frames[0].document.body.innerHTML += '<form method=post>'");
    }
    eval(&page, "frames[0].document.forms[0].submit()");
    is_within(if leads_to_itself { "POST" } else { "POST#in" });
    match way {
      "crashed" => crash(&page),
      "gone back to" => {
        heard.try_iter().for_each(drop);
        page.go(&format!("{site}next"));
        loaded(&heard);
        // Else the browser may have kept the page whole.
        crash(&page);
        assert_eq!(eval(&page, TEXT), "ok");
        page.back();
      }
      "gone back in" => {
        goes("/else");
        is_within("ok");
        eval(&page, "frames[0].old = true; history.back()");
      }
      _ => {
        eval(&page, "history.back()");
        is_within("GET");
        eval(&page, "frames[0].old = true; history.forward()");
      }
    }
    assert!(within(10_000, || eval(&page, IS_ANEW) == true), "{way}");
    if cfg!(target_os = "macos") {
      is_within(if leads_to_itself { "GET" } else { "GET#in" });
    }
    let posts = eval(&page, "fetch('/posts').then(said => said.text())");
    assert_eq!(posts, (before + 1).to_string(), "{way}");
  }
}

#[cfg_attr(windows, test)]
pub fn a_page_that_crashes_too_often_waits_for_the_app() {
  let folder = Folder::new("often");
  let engine = start(&folder);
  let options = PageOptions {
    revive: Revive {
      times: 1,
      within: Duration::from_secs(60),
    },
    ..Default::default()
  };
  let site = site();
  let (page, heard) = open_with(&engine, &format!("{site}one"), options);
  page.go(&format!("{site}two"));
  loaded(&heard);
  let place = |page: &Page| eval(page, "location.pathname");
  crash(&page);
  assert_eq!(place(&page), "/two");
  crash(&page);
  let life = until(&heard, 5000, |life| *life != Life::Awake);
  assert!(matches!(life, Life::Crashed(Crash { of: Part::Page, .. })), "{life:?}");
  let from = Instant::now();
  assert_eq!(page.eval("1").wait(), Err(Error::Crashed));
  assert!(from.elapsed() < Duration::from_millis(500));

  page.reload();
  assert_eq!(place(&page), "/two");
  crash(&page);
  until(&heard, 5000, |life| matches!(life, Life::Crashed(_)));
  page.back();
  assert_eq!(place(&page), "/one");
  crash(&page);
  until(&heard, 5000, |life| matches!(life, Life::Crashed(_)));
  page.go(&format!("{site}three"));
  assert_eq!(place(&page), "/three");
}

#[cfg_attr(windows, test)]
pub fn what_a_crashed_page_may_not_load_leaves_it_so() {
  let folder = Folder::new("nowhere");
  let engine = start(&folder);
  let site = site();
  let (page, heard) = open_with(&engine, &site, never());
  crash(&page);
  until(&heard, 5000, |life| matches!(life, Life::Crashed(_)));
  // A file, which no one takes.
  page.go(&format!("{site}file"));
  until(&heard, 5000, |life| matches!(life, Life::Crashed(_)));
  assert_eq!(page.eval("1").wait(), Err(Error::Crashed));
  page.go(&site);
  assert_eq!(eval(&page, "1"), 1);
}

#[cfg_attr(windows, test)]
pub fn pages_outlive_the_browser() {
  let folder = Folder::new("killed");
  let engine = start(&folder);
  let site = site();
  let work = PageOptions {
    profile: Profile::kept("work"),
    start_scripts: vec!["window.began = true".into()],
    ..Default::default()
  };
  let (first, heard) = open_with(&engine, &format!("{site}in"), work);
  #[cfg(windows)]
  let (told, events) = mpsc::channel();
  #[cfg(windows)]
  first.on_cdp("Network.responseReceived", move |event| {
    if event["type"] == "Document" {
      drop(told.send(event["response"]["url"].clone()));
    }
  });
  let (second, other) = open_with(&engine, &format!("{site}second"), never());
  // A profile with no page of its own.
  let apart = engine.data(&Profile::kept("apart"));
  let mut cookie = Cookie::new("lasts", "yes", "127.0.0.1");
  cookie.expires = Some(std::time::SystemTime::now() + Duration::from_secs(3600));
  apart.set_cookie(cookie).wait().unwrap();
  // Chromium writes cookies down half a minute late, and an ended one not at all.
  let owed = [
    first.eval("new Promise(() => {})"),
    second.eval("new Promise(() => {})"),
  ];
  lives(&heard);

  kill_browser(&folder);
  for owed in owed {
    assert_eq!(owed.wait(), Err(Error::Crashed));
  }
  assert_eq!(eval(&first, "[location.pathname, window.began]"), json!(["/in", true]));
  assert_eq!(lives(&heard), [Life::Awake]);
  #[cfg(windows)]
  {
    first.cdp("Network.enable", json!({})).wait().unwrap();
    first.reload();
    let address = events.recv_timeout(Duration::from_secs(10)).unwrap();
    assert_eq!(address, format!("{site}in"));
  }

  let life = until(&other, 5000, |life| *life != Life::Awake);
  assert!(
    matches!(life, Life::Crashed(Crash { of, .. }) if of == FALLS.0),
    "{life:?}"
  );
  assert_eq!(second.eval("1").wait(), Err(Error::Crashed));
  second.reload();
  assert_eq!(eval(&second, "location.pathname"), "/second");
  assert_eq!(apart.cookies(None).wait().map(|_| ()), Ok(()));
}

#[cfg_attr(windows, test)]
pub fn a_browser_killed_as_pages_are_made_ends_with_them_made() {
  let folder = Folder::new("making");
  let engine = start(&folder);
  let site = site();
  let (_page, _heard) = open_with(&engine, &site, PageOptions::default());
  let pages: Vec<_> = (0..4)
    .map(|number| {
      let options = PageOptions {
        profile: Profile::temporary(format!("of-{number}")),
        ..Default::default()
      };
      engine.open(&format!("{site}{number}"), options, Arc::new(Nowhere), |_| {})
    })
    .collect();
  kill_browser(&folder);
  for (number, page) in pages.iter().enumerate() {
    // What was asked as the browser fell is answered so.
    let is_there = || page.eval("location.pathname").wait() == Ok(json!(format!("/{number}")));
    assert!(within(10_000, is_there), "{number}");
  }
}

#[cfg_attr(windows, test)]
pub fn a_script_that_never_ends_holds_no_page() {
  const FOREVER: &str = "setTimeout(() => { while (true) {} }, 0)";
  let folder = Folder::new("stuck");
  let engine = start(&folder);
  let site = site();
  let (page, _heard) = open_with(&engine, &site, never());
  let hold = || {
    eval(&page, FOREVER);
    assert_eq!(page.eval("1").wait_for(Duration::from_millis(300)), Err(Error::Late));
  };
  hold();
  page.stop();
  assert_eq!(eval(&page, "window.kept = 1"), 1);
  hold();
  page.reload();
  assert!(within(5000, || eval(&page, "window.kept ?? null").is_null()));
  hold();
  page.go(&format!("{site}else"));
  assert!(within(5000, || eval(&page, "location.pathname") == "/else"));
  // One that is only slow is let be.
  eval(
    &page,
    "window.done = 0; setTimeout(() => { const from = Date.now(); while (Date.now() - from < 300) {} done = 1 }, 0)",
  );
  page.stop();
  assert_eq!(eval(&page, "done"), 1);
}

#[cfg_attr(windows, test)]
pub fn a_page_that_hangs_says_so() {
  let folder = Folder::new("hangs");
  let engine = start(&folder);
  let (page, heard) = open_with(&engine, &site(), PageOptions::default());
  eval(&page, "setTimeout(() => { while (true) {} }, 0)");
  lives(&heard);
  press_with(&page, (20, 20), Button::Left);
  until(&heard, 28000, |life| *life == Life::Stuck);
  page.stop();
  until(&heard, 5000, |life| *life == Life::Awake);
}

/// A page shown while it has a size.
#[derive(Default)]
struct Shown(Mutex<Option<(u32, u32)>>);

impl FrameSink for Shown {
  fn size(&self) -> Option<(u32, u32)> {
    *self.0.lock().unwrap()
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

impl Shown {
  fn set(&self, page: &Page, size: Option<(u32, u32)>) {
    *self.0.lock().unwrap() = size;
    page.look();
  }
}

const COUNTS: &str = "window.frames_ = window.ticks = 0; setInterval(() => ticks++, 50); \
                      (function frame() { frames_++; requestAnimationFrame(frame) })()";

fn draws(page: &Page) -> bool {
  let before = eval(page, "frames_").as_u64().unwrap();
  std::thread::sleep(Duration::from_millis(300));
  eval(page, "frames_").as_u64().unwrap() > before
}

#[cfg_attr(windows, test)]
pub fn a_page_nobody_sees_any_more_is_hidden() {
  let folder = Folder::new("hidden");
  let engine = start(&folder);
  let open = |unseen| {
    let (options, shown) = (
      PageOptions {
        unseen,
        ..Default::default()
      },
      Arc::new(Shown::default()),
    );
    let (page, _heard) = open_on(&engine, &site(), options, shown.clone());
    eval(&page, COUNTS);
    (page, shown)
  };
  let state = |page: &Page| eval(page, "document.visibilityState");
  let (hides, shown) = open(Unseen::Hidden);
  let (goes_on, other) = open(Unseen::Awake);
  // One never shown is as if it were seen.
  assert_eq!(state(&hides), "visible");
  assert!(within(5000, || draws(&hides)));
  for size in [Some((800, 600)), None] {
    shown.set(&hides, size);
    other.set(&goes_on, size);
  }
  // Too short to be seen: a view that moves to another window.
  shown.set(&hides, None);
  std::thread::sleep(Duration::from_millis(50));
  shown.set(&hides, Some((800, 600)));
  std::thread::sleep(Duration::from_millis(500));
  assert_eq!(state(&hides), "visible");

  shown.set(&hides, None);
  other.set(&goes_on, None);
  assert!(within(3000, || state(&hides) == "hidden"));
  std::thread::sleep(Duration::from_millis(500));
  assert!(!draws(&hides));
  assert!(state(&goes_on) == "visible" && within(5000, || draws(&goes_on)));

  shown.set(&hides, Some((640, 480)));
  assert!(within(3000, || state(&hides) == "visible"));
  assert!(within(5000, || draws(&hides)));
  assert_eq!(eval(&hides, "[innerWidth, innerHeight]"), json!([640, 480]));
}

fn sleepy(after: u64) -> PageOptions {
  PageOptions {
    unseen: Unseen::Asleep {
      after: Duration::from_millis(after),
    },
    muted: true,
    ..Default::default()
  }
}

#[cfg_attr(windows, test)]
pub fn a_page_sleeps_until_it_is_asked_or_seen() {
  let folder = Folder::new("asleep");
  let engine = start(&folder);
  let shown = Arc::new(Shown::default());
  let (page, heard) = open_on(&engine, &site(), sleepy(700), shown.clone());
  let ticks = |page: &Page| eval(page, "ticks").as_u64().unwrap();
  eval(&page, COUNTS);
  eval(
    &page,
    "window.froze = 0; document.addEventListener('freeze', () => froze++)",
  );
  until(&heard, 5000, |life| *life == Life::Asleep);
  std::thread::sleep(Duration::from_secs(2));
  // Read of the page as it wakes: a tick or two at most came since.
  let slept = eval(&page, "[froze, ticks, performance.now()]");
  until(&heard, 1000, |life| *life == Life::Awake);
  // WebKit has no such event.
  assert_eq!(slept[0], i32::from(cfg!(windows)));
  let from = ticks(&page);
  assert!(from < 60, "it ticked on: {from}");
  assert!(within(3000, || ticks(&page) > from + 5));
  assert!(within(5000, || draws(&page)));

  // It owes an answer for longer than it is to be awake.
  let late = page.eval("new Promise(done => setTimeout(() => done('rang'), 1500))");
  assert_eq!(late.wait(), Ok(json!("rang")));
  assert_eq!(lives(&heard), []);

  until(&heard, 5000, |life| *life == Life::Asleep);
  shown.set(&page, Some((800, 600)));
  until(&heard, 5000, |life| *life == Life::Awake);
  std::thread::sleep(Duration::from_millis(1500));
  assert_eq!(lives(&heard), [], "a page that is seen fell asleep");
  assert_eq!(eval(&page, "document.visibilityState"), "visible");
  shown.set(&page, None);
  until(&heard, 5000, |life| *life == Life::Asleep);
  page.go(&format!("{}second", site()));
  until(&heard, 5000, |life| *life == Life::Awake);
  assert!(within(5000, || eval(&page, "location.pathname") == "/second"));
}

#[cfg_attr(windows, test)]
pub fn a_page_that_plays_does_not_sleep() {
  let folder = Folder::new("plays");
  let engine = Engine::start(EngineOptions {
    folder: folder.0.clone(),
    switches: "--autoplay-policy=no-user-gesture-required".into(),
    ..Default::default()
  })
  .unwrap();
  let (page, heard) = open_with(&engine, &site(), sleepy(3000));
  eval(
    &page,
    "window.sound = new AudioContext(); const tone = sound.createOscillator(); tone.connect(sound.destination); \
     tone.start(); sound.resume().then(() => sound.state)",
  );
  std::thread::sleep(Duration::from_millis(5000));
  assert_eq!(lives(&heard), []);
  eval(&page, "sound.close()");
  until(&heard, 15000, |life| *life == Life::Asleep);
}

#[cfg_attr(windows, test)]
pub fn no_more_pages_are_awake_unseen_than_may_be() {
  let folder = Folder::new("limit");
  let engine = Engine::start(EngineOptions {
    folder: folder.0.clone(),
    awake: Some(2),
    ..Default::default()
  })
  .unwrap();
  let site = site();
  let open = |options| open_with(&engine, &site, options);
  let hour = || sleepy(3_600_000);
  let pages = [open(hour()), open(hour()), open(hour()), open(PageOptions::default())];
  until(&pages[0].1, 5000, |life| *life == Life::Asleep);
  std::thread::sleep(Duration::from_millis(1500));
  assert!(
    pages[1..]
      .iter()
      .all(|(_, heard)| !lives(heard).contains(&Life::Asleep))
  );
  eval(&pages[0].0, "1");
  until(&pages[1].1, 5000, |life| *life == Life::Asleep);
}

#[cfg(windows)]
#[test]
fn a_page_tells_what_it_takes_of_the_memory() {
  static PAGES: [(&str, &str); 1] = [("/frame", "<iframe src='https://other.invalid/'></iframe>")];
  let folder = Folder::new("memory");
  let engine = start(&folder);
  let (page, _heard) = open_with(&engine, &format!("{}frame", site_with(&PAGES)), PageOptions::default());
  let before = page.memory().wait().unwrap();
  eval(
    &page,
    "window.held = Array.from({ length: 100 }, (_, i) => new Array(100000).fill(i + 0.5)); 0",
  );
  let after = page.memory().wait().unwrap();
  println!("{} MB, and {} MB", before >> 20, after >> 20);
  assert!(before > 5 << 20, "{before}");
  assert!(after - before > 60 << 20, "{before} {after}");
}

#[cfg(windows)]
#[test]
fn a_browser_that_does_not_start_is_tried_again() {
  let folder = Folder::new("unstarted");
  std::fs::write(&folder.0, "in the way").unwrap();
  let engine = start(&folder);
  let (told, heard) = mpsc::channel();
  let page = engine.open(&site(), PageOptions::default(), Arc::new(Nowhere), move |event| {
    drop(told.send(event));
  });
  let life = until(&heard, 15000, |_| true);
  let Life::Failed(why) = life else { panic!("{life:?}") };
  // The library's own word: asked, the browser would open a window that says it.
  assert!(why.contains(folder.0.to_str().unwrap()), "{why}");
  let said: Result<Value, _> = page.eval("1").wait();
  assert!(matches!(said, Err(Error::NoBrowser(_))), "{said:?}");
  std::fs::remove_file(&folder.0).unwrap();
  page.reload();
  assert_eq!(eval(&page, "1"), 1);
}

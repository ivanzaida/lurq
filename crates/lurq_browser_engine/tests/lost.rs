//! A page that fell and whose load is lost, or only slow. Needs the machine's WebView2 or WebKit. No window is seen.
#![cfg(any(windows, target_os = "macos"))]
#![cfg_attr(target_os = "macos", allow(dead_code, reason = "run by `mac/main.rs`"))]

mod common;

#[cfg(windows)]
use std::sync::mpsc;
use std::{
  io::{Read, Write},
  net::TcpListener,
  sync::{
    Arc,
    atomic::{AtomicU32, Ordering},
  },
  time::{Duration, Instant},
};

use common::{Folder, crash, eval, open_with, site, start, within};
#[cfg(windows)]
use common::{Loader, Nowhere, Standstill, TEXT, loaded};
#[cfg(windows)]
use lurq_browser_engine::{Engine, EngineOptions, Page, Revive};
use lurq_browser_engine::{Error, Life, PageEvent, PageOptions};
use serde_json::json;

#[cfg(windows)]
type Heard = mpsc::Receiver<PageEvent>;

#[cfg(windows)]
fn revived(times: usize) -> PageOptions {
  PageOptions {
    revive: Revive {
      times,
      within: Duration::from_secs(60),
    },
    ..Default::default()
  }
}

/// One that keeps no process ready for a page to come, so that each load begins a new one.
#[cfg(windows)]
fn unready(folder: &Folder) -> Engine {
  Engine::start(EngineOptions {
    folder: folder.0.clone(),
    switches: "--disable-features=SpareRendererForSitePerProcess".into(),
    ..Default::default()
  })
  .unwrap()
}

/// Whether the page got its document within the time.
#[cfg(windows)]
fn arrives(heard: &Heard, within: Duration) -> bool {
  let from = Instant::now();
  while let Ok(event) = heard.recv_timeout(within.saturating_sub(from.elapsed())) {
    if event == PageEvent::Document {
      return true;
    }
  }
  false
}

/// Has the page fall and `most` of the processes it would come back in stand still. One that was quicker than it was
/// stopped is let go on, and the page falls again.
#[cfg(windows)]
fn lose(page: &Page, heard: &Heard, folder: &Folder, most: usize, fall: impl Fn()) -> Standstill {
  for _ in 0..8 {
    let still = Standstill::of(folder, most);
    heard.try_iter().for_each(drop);
    fall();
    if !arrives(heard, Duration::from_millis(1500)) {
      return still;
    }
    drop(still);
    eval(page, "1");
  }
  panic!("the page came back each time");
}

#[cfg(windows)]
#[test]
fn a_page_whose_load_is_lost_comes_in_a_new_view() {
  let folder = Folder::new("lost");
  let engine = unready(&folder);
  let (page, heard) = open_with(&engine, &site(), revived(9));
  eval(&page, "history.pushState(null, '', '/second')");
  let still = lose(&page, &heard, &folder, 1, || crash(&page));
  let from = Instant::now();
  let said = page
    .eval(&format!(
      "({TEXT}).then(text => [location.pathname, history.length, text])"
    ))
    .wait();
  println!("a page whose load was lost is there in {:?}", from.elapsed());
  // Its history went with the view, and all else is as it was.
  assert_eq!(said, Ok(json!(["/second", 1, "ok"])));
  drop(still);
  crash(&page);
  assert_eq!(eval(&page, "location.pathname"), "/second");
}

/// What was asked of the view by the protocol went with it, and after an ordinary fall it is there still.
#[cfg(windows)]
#[test]
fn a_page_that_comes_in_a_new_view_says_so_before_its_document() {
  const HERE: &str = "globalThis.isHere ?? null";
  let folder = Folder::new("told-anew");
  let engine = unready(&folder);
  let (page, heard) = open_with(&engine, &site(), revived(9));
  let (tells, told) = mpsc::channel();
  page.on_cdp("Runtime.bindingCalled", move |said| {
    drop(tells.send(said["payload"].clone()));
  });
  for (method, params) in [
    ("Runtime.enable", json!({})),
    ("Runtime.addBinding", json!({ "name": "tells" })),
    (
      "Page.addScriptToEvaluateOnNewDocument",
      json!({ "source": "globalThis.isHere = true; tells('new')" }),
    ),
  ] {
    page.cdp(method, params).wait().unwrap();
  }
  // Those of the two that came, in their order.
  let came = |heard: &Heard| {
    let events = heard.try_iter();
    events
      .filter(|event| matches!(event, PageEvent::Ready | PageEvent::Document))
      .collect::<Vec<_>>()
  };
  came(&heard);
  crash(&page);
  assert_eq!(eval(&page, HERE), true);
  assert_eq!(came(&heard), [PageEvent::Document]);
  assert_eq!(told.recv_timeout(Duration::from_secs(5)), Ok(json!("new")));

  let _still = lose(&page, &heard, &folder, 1, || crash(&page));
  assert_eq!(eval(&page, HERE), json!(null));
  assert_eq!(came(&heard), [PageEvent::Ready, PageEvent::Document]);
}

/// The process of a page being made ends before the page went anywhere, so there is nothing to load again in its view.
#[cfg(windows)]
#[test]
fn a_page_that_falls_as_it_is_made_is_made_anew() {
  let folder = Folder::new("unmade");
  let engine = unready(&folder);
  let site = site();
  let (_first, _heard) = open_with(&engine, &site, PageOptions::default());
  let mut still = Standstill::of(&folder, 1);
  let (told, heard) = mpsc::channel();
  let page = engine.open(
    &format!("{site}second"),
    PageOptions::default(),
    Arc::new(Nowhere),
    move |event| drop(told.send(event)),
  );
  assert!(within(10_000, || still.has(1)));
  still.end();
  assert_eq!(eval(&page, "location.pathname"), "/second");
  assert_eq!(heard.try_iter().filter(|event| *event == PageEvent::Ready).count(), 1);
}

#[cfg(windows)]
#[test]
fn a_page_that_does_not_come_back_says_so() {
  let folder = Folder::new("spent");
  let engine = unready(&folder);
  let (page, heard) = open_with(&engine, &site(), revived(0));
  let crashed = |heard: &Heard| {
    let from = Instant::now();
    while let Ok(event) = heard.recv_timeout(Duration::from_secs(20).saturating_sub(from.elapsed())) {
      if matches!(event, PageEvent::Life(Life::Crashed(_))) {
        return true;
      }
    }
    false
  };
  let mut still = lose(&page, &heard, &folder, usize::MAX, || {
    crash(&page);
    assert!(crashed(&heard));
    page.reload();
  });
  let owed = page.eval("1");
  assert!(crashed(&heard), "it is waited for and waited for");
  assert_eq!(owed.wait(), Err(Error::Crashed));
  assert_eq!(page.eval("1").wait(), Err(Error::Crashed));
  // The process it was to be shown in stands still yet.
  still.no_more();
  page.reload();
  assert_eq!(eval(&page, TEXT), "ok");
}

/// The network's process may end by itself, and the browser begins another.
#[cfg(windows)]
#[test]
fn a_load_that_ended_with_the_process_that_loads_is_tried_again() {
  let folder = Folder::new("cut");
  let engine = start(&folder);
  // The one after the crash is never answered.
  let (address, asked) = serves(|before| Duration::from_secs(if before == 1 { 3600 } else { 0 }));
  let (page, heard) = open_with(&engine, &address, PageOptions::default());
  eval(&page, "history.pushState(null, '', '/second')");
  let loader = Loader::of(&folder);
  heard.try_iter().for_each(drop);
  crash(&page);
  assert!(within(5000, || asked.load(Ordering::Relaxed) == 2));
  let from = Instant::now();
  loader.ends();
  assert_eq!(
    eval(&page, "[location.pathname, history.length]"),
    json!(["/second", 2])
  );
  assert!(from.elapsed() < Duration::from_secs(5), "{:?}", from.elapsed());
  let lives = heard.try_iter().filter(|event| matches!(event, PageEvent::Life(_)));
  assert_eq!(lives.collect::<Vec<_>>(), [PageEvent::Life(Life::Awake)]);
}

/// WebView2 says nothing of the end of such a load.
#[cfg(windows)]
#[test]
fn pages_of_data_do_not_load_for_ever() {
  let folder = Folder::new("data");
  let engine = start(&folder);
  let open = || open_with(&engine, "data:text/html,<body>here", PageOptions::default());
  let (falls, goes) = (open(), open());
  let loads = |heard: &Heard| {
    let from = Instant::now();
    while heard.recv_timeout(Duration::from_secs(5)).unwrap() != PageEvent::Loading(true) {
      assert!(from.elapsed() < Duration::from_secs(5));
    }
  };
  let loader = Loader::of(&folder);
  loader.stands_still();
  crash(&falls.0);
  goes.0.go("data:text/html,<body>there");
  loads(&falls.1);
  loads(&goes.1);
  let from = Instant::now();
  loader.ends();
  loaded(&goes.1);
  assert_eq!(eval(&falls.0, TEXT), "here");
  assert!(from.elapsed() < Duration::from_secs(5), "{:?}", from.elapsed());
  // It stays where it was, as with any load that failed.
  assert_eq!(eval(&goes.0, TEXT), "here");
  goes.0.go("data:text/html,<body>there");
  assert!(within(5000, || eval(&goes.0, TEXT) == "there"));
}

/// A server that answers the first at once and each after it so late, and counts them. "/else" is always there.
fn slow(late: Duration) -> (String, Arc<AtomicU32>) {
  serves(move |before| if before > 0 { late } else { Duration::ZERO })
}

/// How late it answers goes by how many it was asked before.
fn serves(late: impl Fn(u32) -> Duration + Copy + Send + 'static) -> (String, Arc<AtomicU32>) {
  let listener = TcpListener::bind("127.0.0.1:0").unwrap();
  let address = format!("http://{}/", listener.local_addr().unwrap());
  let asked = Arc::new(AtomicU32::new(0));
  let counts = Arc::clone(&asked);
  std::thread::spawn(move || {
    for mut stream in listener.incoming().flatten() {
      let counts = Arc::clone(&counts);
      std::thread::spawn(move || {
        let mut said = [0; 4096];
        let read = stream.read(&mut said).unwrap_or(0);
        let is_counted = read > 0
          && ["/else ", "/favicon"].iter().all(|path| {
            let line = format!("GET {path}");
            !said[..read].starts_with(line.as_bytes())
          });
        if is_counted {
          std::thread::sleep(late(counts.fetch_add(1, Ordering::Relaxed)));
        }
        let _ = write!(
          stream,
          "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nCache-Control: no-store\r\nContent-Length: 2\r\n\
           Connection: close\r\n\r\nok"
        );
      });
    }
  });
  (address, asked)
}

#[cfg_attr(windows, test)]
pub fn a_slow_server_is_waited_for_and_asked_once() {
  let folder = Folder::new("slow");
  let engine = start(&folder);
  // Longer than the browser itself is waited for.
  let (address, asked) = slow(Duration::from_secs(14));
  let (page, heard) = open_with(&engine, &address, PageOptions::default());
  eval(&page, "history.pushState(null, '', '/second')");
  heard.try_iter().for_each(drop);
  crash(&page);
  assert_eq!(
    eval(&page, "[location.pathname, history.length]"),
    json!(["/second", 2])
  );
  assert_eq!(asked.load(Ordering::Relaxed), 2);
  let lives = heard.try_iter().filter(|event| matches!(event, PageEvent::Life(_)));
  assert_eq!(lives.collect::<Vec<_>>(), [PageEvent::Life(Life::Awake)]);
}

#[cfg_attr(windows, test)]
pub fn a_page_that_waits_for_its_server_goes_elsewhere_or_stops() {
  let folder = Folder::new("silent");
  let engine = start(&folder);
  let never = Duration::from_secs(3600);
  let open = || {
    let (address, _) = slow(never);
    let (page, heard) = open_with(&engine, &address, PageOptions::default());
    crash(&page);
    let owed = page.eval("location.pathname");
    std::thread::sleep(Duration::from_millis(700));
    (address, page, heard, owed)
  };
  let (address, page, _heard, owed) = open();
  let from = Instant::now();
  page.go(&format!("{address}else"));
  assert_eq!(owed.wait(), Ok(json!("/else")));
  assert!(from.elapsed() < Duration::from_secs(8));

  // What the browser says of the load that was stopped may come after the page was told to go.
  for _ in 0..3 {
    let (address, page, _heard, owed) = open();
    page.stop();
    assert_eq!(owed.wait(), Err(Error::Crashed));
    assert_eq!(page.eval("1").wait(), Err(Error::Crashed));
    page.go(&format!("{address}else"));
    assert_eq!(eval(&page, "location.pathname"), "/else");
  }
}

#[cfg_attr(windows, test)]
pub fn a_page_that_just_fell_goes_where_it_is_told() {
  let folder = Folder::new("told");
  let engine = start(&folder);
  let site = site();
  let (page, _heard) = open_with(&engine, &site, PageOptions::default());
  for place in ["/one", "/two", "/three"] {
    crash(&page);
    page.go(&format!("{site}{}", &place[1..]));
    // One that was back before it was told is where it was until the other document comes.
    assert!(within(8000, || eval(&page, "location.pathname") == place));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(eval(&page, "location.pathname"), place);
  }
}

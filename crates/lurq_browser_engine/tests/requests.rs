//! Needs the machine's WebView2 or WebKit. No window is seen.
#![cfg(any(windows, target_os = "macos"))]
#![cfg_attr(target_os = "macos", allow(dead_code, reason = "run by `mac/main.rs`"))]

mod common;

use std::{
  sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
  },
  time::Duration,
};

use common::{
  Folder, Nowhere, RIGHT, TEXT, answering, eval, kill_browser, loaded, may_be_asked, open_with, press_until,
  press_with, site, site_with, start, within,
};
use lurq_browser_engine::{Button, Opens, Page, PageOptions, Request};
use serde_json::json;

#[cfg_attr(windows, test)]
pub fn a_navigation_is_refused_at_once_or_allowed_later() {
  let (folder, site) = (Folder::new("navigate"), site());
  let engine = start(&folder);
  let (asked, heard) = mpsc::channel();
  let options = answering(move |request| match request {
    Request::Navigate { address, reply, .. } if address.contains("refused") => drop(reply),
    Request::Navigate { address, reply, .. } if address.contains("later") => drop(asked.send((address, reply))),
    other => other.by_default(),
  });
  let (page, events) = open_with(&engine, &site, options);

  page.go(&format!("{site}refused"));
  loaded(&events);
  assert_eq!(eval(&page, "location.href"), site);

  page.go(&format!("{site}later"));
  let (address, reply) = heard.recv_timeout(Duration::from_secs(15)).unwrap();
  assert_eq!(address, format!("{site}later"));
  std::thread::sleep(Duration::from_millis(200));
  assert_eq!(eval(&page, "location.href"), site);
  reply.allow();
  assert!(within(15000, || eval(&page, "location.href") == address));
  assert!(heard.try_recv().is_err(), "asked again for what was allowed");
}

#[cfg_attr(windows, test)]
pub fn a_page_says_whether_a_person_sends_it_elsewhere() {
  static PAGES: [(&str, &str); 5] = [
    (
      "/timer",
      "<script>setTimeout(() => location = '/to-timed', 100)</script>",
    ),
    ("/refresh", "<meta http-equiv=refresh content='0;url=/refreshed'>"),
    ("/opens", "<script>setTimeout(() => open('/here'), 100)</script>"),
    (
      "/link",
      "<body style=margin:0><a href=/to-pressed style=display:block;width:300px;height:200px>go</a>",
    ),
    (
      "/form",
      "<body style=margin:0><form method=post action=/sent><button style=width:300px;height:200px>go</button></form>",
    ),
  ];
  let (folder, site) = (Folder::new("by-person"), site_with(&PAGES));
  let engine = start(&folder);
  let (told, heard) = mpsc::channel();
  let of = site.clone();
  let options = answering(move |request| match request {
    Request::Navigate {
      address,
      by_person,
      reply,
    } => {
      let path = address.replace(&of, "/");
      // Allowed later, the page is sent there by the engine, and it is the page's own doing still.
      if path == "/to-timed" {
        std::thread::spawn(move || {
          std::thread::sleep(Duration::from_millis(100));
          reply.allow();
        });
      } else {
        reply.allow();
      }
      let _ = told.send((path, by_person));
    }
    other => other.by_default(),
  });
  let soon = |path: &str, limit: Duration| {
    let mut asked = std::iter::from_fn(|| heard.recv_timeout(limit).ok());
    asked.find_map(|(of, by_person)| (of == path).then_some(by_person))
  };
  let asked = |path: &str| soon(path, common::STARTS).unwrap_or_else(|| panic!("{path} was not asked"));
  // No one has pressed anything yet, which macOS goes by.
  let (page, _events) = open_with(&engine, &format!("{site}timer"), options);
  assert_eq!(asked("/timer"), cfg!(windows), "the app's own");
  assert!(!asked("/to-timed"), "a timer");
  assert!(!asked("/timed"), "its redirect");
  page.go(&format!("{site}refresh"));
  assert!(!asked("/refreshed"), "a refresh");
  page.reload();
  assert!(!asked("/refreshed"), "what it said as it first came");
  page.go(&format!("{site}opens"));
  assert!(!asked("/here"), "a window that a script opened, let go here");

  // A page just begun takes a moment to be led the pointer.
  let pressed = |path: &str| press_until(&page, (50, 50), || soon(path, Duration::from_secs(1)));
  // A press before the next page is there is one in the last, whose link leads elsewhere.
  let goes = |path: &str| {
    page.go(&format!("{site}{path}"));
    let is_there = || eval(&page, "location.pathname + document.readyState") == format!("/{path}complete");
    assert!(within(15_000, is_there), "{path}");
  };
  goes("link");
  assert!(pressed("/to-pressed"), "a link");
  assert!(asked("/pressed"), "its redirect");
  goes("form");
  assert!(pressed("/sent"), "a form");
}

#[cfg_attr(windows, test)]
pub fn a_form_is_sent_again_only_where_the_app_says_so() {
  static PAGES: [(&str, &str); 6] = [
    ("/form", "<form method=post action=/method><button>send</button></form>"),
    (
      "/form-to-place",
      "<form method=post action='/method#in'><button>send</button></form>",
    ),
    (
      "/form-led",
      "<form method=post action='/307-method%23in'><button>send</button></form>",
    ),
    (
      "/form-left",
      "<form method=post action='/to-method%23in'><button>send</button></form>",
    ),
    (
      "/form-seen",
      "<form method=post action='/303-method%23in'><button>send</button></form>",
    ),
    (
      "/form-own",
      "<form method=post action=/own><button>send</button></form>",
    ),
  ];
  let (folder, site) = (Folder::new("resend"), site_with(&PAGES));
  let engine = start(&folder);
  let (asked, heard) = mpsc::channel();
  let options = answering(move |request| match request {
    Request::Resend { address, reply } => drop(asked.send((address, reply))),
    Request::Menu { items, reply, .. } => {
      let reload = items.iter().find(|item| item.name == "reload");
      reply.give(reload.expect("the menu loads a page again").id);
    }
    other => other.by_default(),
  });
  let (page, _events) = open_with(&engine, &format!("{site}form"), options);
  let wanted = || heard.recv_timeout(Duration::from_secs(15)).expect("it is not asked");
  let is_at = |text: &str| within(15_000, || eval(&page, "document.body?.innerText ?? null") == text);
  let marks = || eval(&page, "document.body.append(' old'); 1");
  let sends = |form: &str| {
    page.go(&format!("{site}{form}"));
    assert!(is_at("send"), "{form}");
    eval(&page, "document.forms[0].submit()");
  };
  let is_asked = |from: &str, there: &str| {
    let there = format!("{site}{there}");
    assert_eq!(eval(&page, "location.href"), there, "{from}");
    marks();
    // The menu may have been pressed once too often.
    heard.try_iter().for_each(drop);
    page.reload();
    let (address, reply) = wanted();
    assert_eq!(address, there, "{from}");
    assert_eq!(eval(&page, TEXT), "POST old", "{from}: it was not waited for");
    reply.refuse();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(eval(&page, TEXT), "POST old", "{from}: refused, the page is another");

    page.reload();
    wanted().1.allow();
    assert!(is_at("POST"), "{from}: allowed, it is not loaded again");
    assert_eq!(eval(&page, "location.href"), there, "{from}: its place is lost");

    // A page just begun takes a moment to be led the pointer.
    marks();
    let by_menu = std::iter::repeat_with(|| {
      press_with(&page, (600, 400), Button::Right);
      heard.recv_timeout(Duration::from_secs(1)).ok()
    });
    let (_, reply) = by_menu.take(8).flatten().next().expect("the menu asks nobody");
    assert_eq!(eval(&page, TEXT), "POST old", "{from}: the menu did not wait");
    reply.allow();
    assert!(is_at("POST"), "{from}: the menu loads nothing");
  };
  sends("form");
  assert!(is_at("POST"));
  is_asked("form", "method");
  eval(&page, "location.hash = 'in'");
  is_asked("a place gone to after", "method#in");
  for form in ["form-to-place", "form-led"] {
    sends(form);
    assert!(is_at("POST"), "{form}");
    is_asked(form, "method#in");
  }

  // Led on without the form, the page is not of it.
  heard.try_iter().for_each(drop);
  for (form, there) in [
    ("form-left", "method#in"),
    ("form-seen", "method#in"),
    ("form-own", "own"),
  ] {
    for by_menu in [false, true] {
      sends(form);
      assert!(is_at("GET"), "{form}");
      assert_eq!(eval(&page, "location.href"), format!("{site}{there}"), "{form}");
      marks();
      let is_loaded = if by_menu {
        (0..8).any(|_| {
          press_with(&page, (600, 400), Button::Right);
          within(1000, || eval(&page, "document.body?.innerText ?? null") == "GET")
        })
      } else {
        page.reload();
        is_at("GET")
      };
      assert!(heard.try_recv().is_err(), "{form}: asked where the form is not sent");
      assert!(is_loaded, "{form}: it is not loaded again");
    }
  }

  // The form is of the page it led to alone.
  page.go(&format!("{site}form"));
  assert!(is_at("send"));
  marks();
  page.reload();
  assert!(is_at("send"));
  assert!(heard.try_recv().is_err(), "asked where no form is sent");
}

#[cfg_attr(windows, test)]
pub fn a_permission_is_the_apps_each_time() {
  let (folder, site) = (Folder::new("permission"), site());
  let engine = start(&folder);
  let asked = Arc::new(Mutex::new(Vec::new()));
  let told = Arc::clone(&asked);
  let options = answering(move |request| match request {
    Request::Permission { site, what, reply } => {
      let mut told = told.lock().unwrap();
      told.push((site, what));
      // From another thread, a little later, as a person would.
      if told.len() == 1 {
        std::thread::spawn(move || {
          std::thread::sleep(Duration::from_millis(100));
          reply.allow();
        });
      }
    }
    other => other.by_default(),
  });
  let (page, events) = open_with(&engine, &site, options);
  may_be_asked(&page);
  let ask = || eval(&page, RIGHT.1);
  assert_eq!(ask(), "granted");
  if cfg!(target_os = "macos") {
    // WebKit asks once a document.
    events.try_iter().for_each(drop);
    page.reload();
    loaded(&events);
  }
  assert_eq!(ask(), "denied");
  let asked = asked.lock().unwrap();
  assert_eq!(*asked, vec![(site.clone(), RIGHT.0); 2]);
}

#[cfg_attr(windows, test)]
pub fn a_download_goes_where_the_app_says_or_nowhere() {
  let (folder, site) = (Folder::new("download"), site());
  let engine = start(&folder);
  std::fs::create_dir_all(&folder.0).unwrap();
  let file = folder.0.join("chosen.bin");
  let (asked, heard) = mpsc::channel();
  let chosen = file.clone();
  let options = answering(move |request| match request {
    Request::Download {
      address,
      suggested,
      size,
      reply,
    } => {
      let _ = asked.send((address, suggested.clone(), size));
      reply.give(chosen.clone());
    }
    other => other.by_default(),
  });
  let (page, _events) = open_with(&engine, &site, options);
  page.go(&format!("{site}file"));
  let (address, suggested, size) = heard.recv_timeout(Duration::from_secs(15)).unwrap();
  assert_eq!((address, size), (format!("{site}file"), Some(5)));
  assert_eq!(suggested.file_name().unwrap(), "notes.bin");
  assert!(within(15000, || std::fs::read(&file).is_ok_and(|bytes| bytes == b"bytes")));

  let (page, _events) = open_with(&engine, &site, PageOptions::default());
  page.go(&format!("{site}file"));
  std::thread::sleep(Duration::from_millis(700));
  assert!(!suggested.exists(), "downloaded with no leave to {suggested:?}");
}

#[cfg_attr(windows, test)]
pub fn a_window_a_page_asks_for_is_the_apps_to_open() {
  let (folder, site) = (Folder::new("window"), site());
  let engine = start(&folder);
  let (asked, heard) = mpsc::channel();
  let options = answering(move |request| match request {
    Request::Window { address, reply, .. } => {
      let _ = asked.send(address.clone());
      if address.ends_with("here") {
        reply.give(Opens::Here)
      } else {
        reply.refuse()
      }
    }
    other => other.by_default(),
  });
  let (page, _events) = open_with(&engine, &site, options);
  let open = |to: &str| {
    eval(&page, &format!("void open('{site}{to}')"));
    heard.recv_timeout(Duration::from_secs(15)).unwrap()
  };
  assert_eq!(open("refused"), format!("{site}refused"));
  std::thread::sleep(Duration::from_millis(300));
  assert_eq!(eval(&page, "location.href"), site);
  assert_eq!(open("here"), format!("{site}here"));
  assert!(within(15000, || eval(&page, "location.href") == format!("{site}here")));
}

#[cfg_attr(windows, test)]
pub fn a_page_is_as_its_options_say() {
  let (folder, site) = (Folder::new("options"), site());
  let engine = start(&folder);
  let options = PageOptions {
    user_agent: Some("lurq-test".into()),
    start_scripts: vec![
      "window.first = document.readyState".into(),
      "window.second = window.first".into(),
    ],
    zoom: 2.0,
    ..Default::default()
  };
  let (page, _events) = open_with(&engine, &site, options);
  let said = eval(
    &page,
    "[navigator.userAgent, window.first, window.second, innerWidth].join()",
  );
  assert_eq!(said, "lurq-test,loading,loading,640");

  let still = PageOptions {
    runs_scripts: false,
    ..Default::default()
  };
  let (page, _events) = open_with(
    &engine,
    "data:text/html,<title>before</title><script>document.title='after'</script>",
    still,
  );
  #[cfg(windows)]
  {
    let title = page.cdp("DOM.getDocument", json!({ "depth": -1 })).wait();
    let title = title.unwrap().to_string();
    assert!(
      title.contains("before") && !title.contains("nodeValue\":\"after\""),
      "{title}"
    );
  }
  #[cfg(target_os = "macos")]
  assert_eq!(eval(&page, "document.title"), "before");
}

/// Each held by the app as its page, and then the browser, is closed.
#[cfg_attr(windows, test)]
pub fn a_page_closes_with_what_it_asked_unanswered() {
  const PAGES: &[(&str, &str)] = &[
    ("/dialog", "<script>setTimeout(() => alert('?'), 50)</script>"),
    #[cfg(windows)]
    (
      "/place",
      "<script>navigator.geolocation.getCurrentPosition(() => {})</script>",
    ),
    ("/file-of", "<script>setTimeout(() => location = '/file', 50)</script>"),
    ("/in-of", "<script>setTimeout(() => location = '/secret', 50)</script>"),
    ("/window", "<script>setTimeout(() => open('/'), 50)</script>"),
  ];
  let (folder, address) = (Folder::new("left"), site_with(PAGES));
  let engine = start(&folder);
  let ask = |path: &str| {
    let (asked, heard) = mpsc::channel();
    let options = answering(move |request| match request {
      Request::Navigate { reply, .. } => reply.allow(),
      other => drop(asked.send(other)),
    });
    let page = engine.open(&format!("{address}{path}"), options, Arc::new(Nowhere), |_| {});
    let request = heard.recv_timeout(common::STARTS);
    (page, request.unwrap_or_else(|_| panic!("{path} asked nothing")))
  };
  let paths = PAGES.iter().map(|(path, _)| &path[1..]);
  for path in paths.clone() {
    let (page, request) = ask(path);
    drop(page);
    std::thread::sleep(Duration::from_millis(100));
    drop(request);
  }
  let left: Vec<_> = paths.map(ask).collect();
  let (pages, requests): (Vec<_>, Vec<_>) = left.into_iter().unzip();
  drop(engine);
  drop(pages);
  drop(requests);
}

/// A browser that ends with something of its page's unanswered takes the program down with it where that is not let go
/// of first.
fn falls_with(name: &str, body: &'static str, asks: impl Fn(&Page, &str)) {
  let folder = Folder::new(name);
  let engine = start(&folder);
  let site = site_with(Box::leak(Box::new([("/", body)])));
  let (told, heard) = mpsc::channel();
  // As the page comes back it may ask once more, and is not there until it is answered.
  let is_asked = AtomicBool::new(false);
  let options = answering(move |request| match request {
    Request::Navigate { reply, .. } => reply.allow(),
    other if is_asked.swap(true, Ordering::Relaxed) => other.by_default(),
    other => drop(told.send(other)),
  });
  let (page, _events) = open_with(&engine, &site, options);
  // A page just begun takes a moment to be led the pointer.
  let asked = std::iter::repeat_with(|| {
    asks(&page, &site);
    heard.recv_timeout(Duration::from_secs(1)).ok()
  });
  let asked = asked.take(8).flatten().next().expect("nothing was asked for");
  kill_browser(&folder);
  assert!(within(10_000, || page.eval("1 + 1").wait() == Ok(json!(2))));
  drop((page, engine));
  drop(asked);
}

#[cfg_attr(windows, test)]
pub fn a_browser_falls_with_a_menu_open() {
  falls_with("fell-menu", "<body>text", |page, _| {
    press_with(page, (20, 10), Button::Right)
  });
}

#[cfg_attr(windows, test)]
pub fn a_browser_falls_with_a_dialog_open() {
  let ask = "setTimeout(() => alert('one'), 0)";
  falls_with("fell-dialog", "text", |page, _| {
    drop(page.eval(ask).wait_for(Duration::from_millis(300)))
  });
}

#[cfg_attr(windows, test)]
pub fn a_browser_falls_as_a_site_asks_to_sign_in() {
  falls_with("fell-sign-in", "text", |page, site| page.go(&format!("{site}secret")));
}

#[cfg_attr(windows, test)]
pub fn a_browser_falls_with_a_right_a_window_and_a_file_wanted() {
  let ask =
    |script: &'static str| move |page: &Page, _: &str| drop(page.eval(script).wait_for(Duration::from_millis(300)));
  #[cfg(windows)]
  falls_with("fell-right", "text", ask("Notification.requestPermission(); 1"));
  falls_with("fell-window", "text", ask("open('/two'); 1"));
  falls_with(
    "fell-files",
    "<input type=file>",
    ask("document.querySelector('input').click()"),
  );
}

/// Saved it would be among the person's own downloads.
#[cfg_attr(windows, test)]
pub fn a_file_no_one_answered_for_is_not_saved() {
  let folder = Folder::new("unsaved");
  let engine = start(&folder);
  let site = site();
  for (over, name) in ["closed", "sent elsewhere", "fallen"].into_iter().enumerate() {
    let (told, heard) = mpsc::channel();
    let options = answering(move |request| match request {
      Request::Navigate { reply, .. } => reply.allow(),
      other => drop(told.send(other)),
    });
    let (page, _events) = open_with(&engine, &site, options);
    page.go(&format!("{site}file"));
    let asked = heard.recv_timeout(Duration::from_secs(5)).unwrap();
    let Request::Download { suggested, reply, .. } = asked else {
      panic!("not a file")
    };
    let kept = match over {
      0 => {
        drop(page);
        None
      }
      1 => {
        page.go(&site);
        Some(page)
      }
      _ => {
        kill_browser(&folder);
        Some(page)
      }
    };
    std::thread::sleep(Duration::from_millis(1500));
    let is_saved = suggested.exists();
    let _ = std::fs::remove_file(&suggested);
    assert!(!is_saved, "{name}");
    drop((reply, kept));
  }
}

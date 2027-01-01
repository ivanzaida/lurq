//! Needs the machine's WebView2 or WebKit. No window is seen.
#![cfg(any(windows, target_os = "macos"))]
#![cfg_attr(target_os = "macos", allow(dead_code, reason = "run by `mac/main.rs`"))]

mod common;

use std::{
  path::{Path, PathBuf},
  time::Duration,
};

use common::{Folder, cookies, eval, open_with, site, start};
#[cfg(windows)]
use common::{Nowhere, crash, kill_browser, processes, within};
use lurq_browser_engine::{Data, Engine, Error, Page, PageOptions, Profile};
use serde_json::{Value, json};

fn open(engine: &Engine, profile: &Profile, address: &str) -> Page {
  let options = PageOptions {
    profile: profile.clone(),
    ..Default::default()
  };
  open_with(engine, address, options).0
}

fn sign_in(engine: &Engine, profile: &Profile, site: &str) {
  let page = open(engine, profile, &format!("{site}in"));
  eval(
    &page,
    "localStorage.setItem('kept', 'MARKER-LOCAL'); sessionStorage.setItem('kept', 'yes')",
  );
  assert_eq!(
    kept(&page),
    json!({ "cookies": ["lasts", "session"], "local": "MARKER-LOCAL", "tab": "yes" })
  );
}

fn clear(engine: &Engine, profile: &Profile) {
  engine.data(profile).clear(&[Data::All], None).wait().unwrap();
}

fn kept(page: &Page) -> Value {
  let mut names = cookies(page);
  names.sort();
  json!({ "cookies": names, "local": eval(page, "localStorage.getItem('kept')"), "tab": eval(page, "sessionStorage.getItem('kept')") })
}

fn nothing() -> Value {
  json!({ "cookies": [], "local": null, "tab": null })
}

fn sessions() -> [Profile; 2] {
  ["2c98f014-405a-40e3-90d4-1424fd2196a8", "b"].map(|id| Profile::kept(format!("session-{id}")))
}

#[cfg_attr(windows, test)]
pub fn what_is_kept_is_kept_apart() {
  let (folder, site) = (Folder::new("kept"), site());
  let [one, two] = sessions();
  let engine = start(&folder);
  sign_in(&engine, &Profile::kept("shared"), &site);
  assert_eq!(kept(&open(&engine, &one, &site)), nothing());
  sign_in(&engine, &one, &site);
  drop(engine);

  std::thread::sleep(Duration::from_secs(1));
  // The system has a place of its own for them on macOS.
  #[cfg(windows)]
  assert!(!files_with(&folder.0, &["MARKER-LOCAL"]).is_empty());

  let engine = start(&folder);
  let lasting = json!({ "cookies": ["lasts"], "local": "MARKER-LOCAL", "tab": null });
  assert_eq!(kept(&open(&engine, &Profile::kept("shared"), &site)), lasting);
  assert_eq!(kept(&open(&engine, &one, &site)), lasting);
  assert_eq!(kept(&open(&engine, &two, &site)), nothing());
  assert_eq!(kept(&open(&engine, &Profile::default(), &site)), nothing());

  clear(&engine, &one);
  assert_eq!(kept(&open(&engine, &one, &site)), nothing());
  assert_eq!(kept(&open(&engine, &Profile::kept("shared"), &site)), lasting);
}

#[cfg_attr(windows, test)]
pub fn a_temporary_profile_is_shared_while_it_lasts_and_leaves_nothing() {
  let (folder, site) = (Folder::new("temporary"), site());
  let engine = start(&folder);
  let first = open(&engine, &Profile::default(), &format!("{site}in"));
  eval(&first, "localStorage.setItem('kept', 'MARKER-LOCAL')");
  let second = open(&engine, &Profile::default(), &site);
  assert_eq!(
    kept(&second),
    json!({ "cookies": ["lasts", "session"], "local": "MARKER-LOCAL", "tab": null })
  );
  clear(&engine, &Profile::default());
  let from = std::time::Instant::now();
  while kept(&second) != nothing() {
    assert!(
      from.elapsed() < Duration::from_secs(3),
      "an open page still has {}",
      kept(&second)
    );
    std::thread::sleep(Duration::from_millis(2));
  }
  println!("an open page saw it cleared after {:?}", from.elapsed());
  eval(&first, "localStorage.setItem('kept', 'MARKER-LOCAL')");
  drop((first, second, engine));

  let engine = start(&folder);
  assert_eq!(kept(&open(&engine, &Profile::default(), &site)), nothing());
  drop(engine);
  std::thread::sleep(Duration::from_secs(1));
  assert_eq!(files_with(&folder.0, &["MARKER-LOCAL"]), Vec::<PathBuf>::new());
}

#[cfg_attr(windows, test)]
pub fn a_forgotten_profile_has_nothing_left_in_its_name() {
  let (folder, site) = (Folder::new("forgotten"), site());
  let engine = start(&folder);
  let agent = Profile::temporary("agent");
  // At once, as the browser still closes it, and with no page left in the whole browser.
  for wait in [0, 0, 0, 0, 1500] {
    sign_in(&engine, &agent, &site);
    engine.forget(&agent).unwrap();
    std::thread::sleep(Duration::from_millis(wait));
    assert_eq!(kept(&open(&engine, &agent, &site)), nothing());
    engine.forget(&agent).unwrap();
  }
}

#[cfg_attr(windows, test)]
pub fn a_page_keeps_the_profile_it_is_in_after_that_was_forgotten() {
  let (folder, site) = (Folder::new("parted"), site());
  let engine = start(&folder);
  let agent = Profile::temporary("agent");
  let old = open(&engine, &agent, &format!("{site}in"));
  eval(
    &old,
    "localStorage.setItem('kept', 'old'); sessionStorage.setItem('kept', 'yes')",
  );
  let signed_in = json!({ "cookies": ["lasts", "session"], "local": "old", "tab": "yes" });
  let names = |data: &lurq_browser_engine::ProfileData| data.cookies(None).wait().map(|cookies| cookies.len());
  let data = engine.data(&agent);
  engine.forget(&agent).unwrap();

  let new = open(&engine, &agent, &site);
  assert_eq!((kept(&new), kept(&old)), (nothing(), signed_in.clone()));
  assert_eq!((names(&data), names(&engine.data(&agent))), (Ok(2), Ok(0)));
  eval(&new, "localStorage.setItem('kept', 'new')");
  let beside = open(&engine, &agent, &site);
  assert_eq!(eval(&beside, "localStorage.getItem('kept')"), "new");
  assert_eq!(kept(&old), signed_in);

  drop(old);
  assert_eq!(names(&data), Err(Error::Gone));
  assert_eq!(eval(&new, "localStorage.getItem('kept')"), "new");
}

#[cfg_attr(windows, test)]
pub fn a_kept_profile_is_not_forgotten() {
  let (folder, site) = (Folder::new("unforgotten"), site());
  let engine = start(&folder);
  let work = Profile::kept("work");
  sign_in(&engine, &work, &site);
  assert!(matches!(engine.forget(&work), Err(Error::Wrong(_))));
  let all = json!({ "cookies": ["lasts", "session"], "local": "MARKER-LOCAL", "tab": null });
  assert_eq!(kept(&open(&engine, &work, &site)), all);
}

#[cfg(windows)]
#[test]
fn forgotten_profiles_leave_no_process() {
  let (folder, site) = (Folder::new("processes"), site());
  let engine = start(&folder);
  let first = open(&engine, &Profile::default(), &site);
  // The browser begins and ends some of its own at first.
  std::thread::sleep(Duration::from_secs(5));
  let before = processes(&folder);
  let is_as_before = || within(20_000, || processes(&folder).len() <= before.len());
  let all = || (0..8).map(|number| Profile::temporary(format!("agent-{number}")));

  for agent in all() {
    drop(open(&engine, &agent, &format!("{site}in")));
    engine.forget(&agent).unwrap();
  }
  assert!(is_as_before(), "{before:?} {:?}", processes(&folder));

  // Forgotten with their pages open, and as they are made.
  let pages: Vec<_> = all().map(|agent| (open(&engine, &agent, &site), agent)).collect();
  for (_, agent) in &pages {
    engine.forget(agent).unwrap();
  }
  crash(&pages[0].0);
  assert_eq!(eval(&pages[0].0, "1"), 1);
  drop(pages);
  for agent in all() {
    let options = PageOptions {
      profile: agent.clone(),
      ..Default::default()
    };
    drop(engine.open(&site, options, std::sync::Arc::new(Nowhere), |_| {}));
    engine.forget(&agent).unwrap();
  }
  assert!(is_as_before(), "{before:?} {:?}", processes(&folder));

  // One that the browser fell with goes on in it, and ends with its page.
  let agent = Profile::temporary("agent");
  let page = open(&engine, &agent, &site);
  engine.forget(&agent).unwrap();
  kill_browser(&folder);
  // What is asked as the browser falls is answered so.
  let is_there = |page: &Page| page.eval("1").wait() == Ok(json!(1));
  assert!(within(10_000, || is_there(&page) && is_there(&first)));
  drop(page);
  assert!(is_as_before(), "{before:?} {:?}", processes(&folder));
}

/// WebView2 leaves a folder for each name a profile had, so an app that forgets one after another is not to have more
/// and more of them.
#[cfg(windows)]
#[test]
fn a_profile_takes_the_folder_of_one_that_is_gone() {
  let (folder, site) = (Folder::new("folders"), site());
  let engine = start(&folder);
  let _first = open(&engine, &Profile::default(), &site);
  let agent = Profile::temporary("agent");
  // The browser begins and ends some of its own at first.
  std::thread::sleep(Duration::from_secs(5));
  let before = processes(&folder).len();
  let folders = || {
    let all = std::fs::read_dir(folder.0.join("EBWebView")).unwrap().flatten();
    all
      .filter(|entry| entry.file_name().to_string_lossy().ends_with("-agent"))
      .count()
  };
  for round in 0..2 {
    for _ in 0..3 {
      assert_eq!(kept(&open(&engine, &agent, &site)), nothing());
      sign_in(&engine, &agent, &site);
      engine.forget(&agent).unwrap();
    }
    assert_eq!(folders(), 3, "{round}");
    if round == 0 {
      // A name is free twenty seconds after its profile was cleared, which takes seconds too on a busy machine.
      assert!(within(60_000, || processes(&folder).len() <= before), "not cleared");
      std::thread::sleep(Duration::from_secs(24));
    }
  }
}

fn files_with(folder: &Path, texts: &[&str]) -> Vec<PathBuf> {
  let mut found = Vec::new();
  for entry in std::fs::read_dir(folder).into_iter().flatten().flatten() {
    let path = entry.path();
    if path.is_dir() {
      found.extend(files_with(&path, texts));
    } else if let Ok(bytes) = std::fs::read(&path) {
      let wide = |text: &str| text.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>();
      let has = |part: &[u8]| bytes.windows(part.len()).any(|window| window == part);
      if texts.iter().any(|text| has(text.as_bytes()) || has(&wide(text))) {
        found.push(path);
      }
    }
  }
  found
}

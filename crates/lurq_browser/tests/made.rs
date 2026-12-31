//! A page that is made anew says so. No window is seen.
#![cfg(any(windows, target_os = "macos"))]
#![cfg_attr(target_os = "macos", allow(dead_code, reason = "run by `mac/main.rs`"))]

#[path = "../../lurq_browser_engine/tests/common/mod.rs"]
mod common;

use common::{Folder, site, within};
#[cfg(windows)]
use lurq_browser::Life;
use lurq_browser::{Browser, EngineOptions, PageOptions, WebPage};
use serde_json::{Value, json};

fn start(folder: &Folder) -> Browser {
  Browser::start(EngineOptions {
    folder: folder.0.clone(),
    ..Default::default()
  })
  .unwrap()
}

/// What a script says, and how many times the page was made as it says it.
fn says(page: &WebPage, script: &str) -> (Value, u64) {
  let said = page.eval(script).wait_for(common::STARTS).unwrap();
  (said, page.made().get_untracked())
}

/// The scripts an app adds by the protocol are there after a crash, and gone with the browser: the number tells which.
#[cfg(windows)]
#[test]
fn an_app_tells_a_page_that_came_back_from_one_made_anew() {
  const HERE: &str = "globalThis.isHere ?? null";
  let folder = Folder::new("made");
  let browser = start(&folder);
  let page = browser.open(&site(), PageOptions::default());
  assert_eq!(says(&page, "1"), (json!(1), 1));
  let adds = || {
    let source = json!({ "source": "globalThis.isHere = true", "runImmediately": true });
    page.cdp("Page.addScriptToEvaluateOnNewDocument", source)
  };
  adds().wait().unwrap();
  assert_eq!(says(&page, HERE), (json!(true), 1));

  assert!(page.cdp("Page.crash", json!({})).wait().is_err());
  assert_eq!(says(&page, HERE), (json!(true), 1));

  common::kill_browser(&folder);
  assert!(within(20_000, || page.made().get_untracked() == 2));
  // Asked for again as it is told, it is there for what is asked after.
  let asked = adds();
  assert_eq!(says(&page, HERE), (json!(true), 2));
  asked.wait().unwrap();
}

/// So is one that was never made, once it is.
#[cfg(windows)]
#[test]
fn a_page_that_could_not_be_made_is_made_once() {
  let folder = Folder::new("unmade-yet");
  std::fs::write(&folder.0, "in the way").unwrap();
  let browser = start(&folder);
  let page = browser.open(&site(), PageOptions::default());
  let failed = || matches!(page.life().get_untracked(), Life::Failed(_));
  assert!(within(15_000, failed));
  assert_eq!(page.made().get_untracked(), 0);
  std::fs::remove_file(&folder.0).unwrap();
  page.reload();
  assert_eq!(says(&page, "1"), (json!(1), 1));
}

/// WebKit ends no script: the page that is held by one is made anew.
#[cfg(target_os = "macos")]
pub fn a_page_left_for_a_script_that_never_ends_is_made_anew() {
  let folder = Folder::new("made");
  let browser = start(&folder);
  let page = browser.open(&site(), PageOptions::default());
  // Before it is there the script would hold the empty document, which is not known to hang.
  let is_there = || !page.loading().get_untracked();
  assert!(within(common::STARTS.as_millis() as u64, is_there));
  assert_eq!(says(&page, "1"), (json!(1), 1));
  says(&page, "setTimeout(() => { while (true) {} }, 0)");
  std::thread::sleep(std::time::Duration::from_millis(300));
  page.reload();
  assert!(within(10_000, || page.made().get_untracked() == 2));
  assert_eq!(says(&page, "1"), (json!(1), 2));
}

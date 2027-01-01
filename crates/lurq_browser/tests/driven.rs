//! An app that drives a desk by itself, with a cursor of its own. A window, where there is one, is past every monitor.
#![cfg(any(windows, target_os = "macos"))]
#![cfg_attr(target_os = "macos", allow(dead_code, reason = "run by `mac/main.rs`"))]

mod desk;

use std::{
  sync::{Arc, Mutex, mpsc},
  time::Duration,
};

use desk::{Meanwhile, Shop, call, meanwhile, node, now, options, stage::Stage};
use lurq::app::events::MouseButton;
use lurq_browser::agent::{AgentOptions, Answer, Desk, Failure, Press, Why};
use serde_json::{Value, json};

fn run(desk: &Desk, tool: &str, args: Value) -> Result<Answer, Failure> {
  now(desk.run(&format!("page_{tool}"), args))
}

fn runs(desk: &Desk, tool: &'static str, args: Value) -> Meanwhile<Result<Answer, Failure>> {
  let desk = desk.clone();
  meanwhile(move || run(&desk, tool, args))
}

/// Why, and whether anything was done. The words are those of `call`.
fn failed(desk: &Desk, tool: &str, args: Value) -> (Why, bool) {
  let failure = run(desk, tool, args.clone()).unwrap_err();
  // The browser counts what it is asked, and says the number.
  let words = |said: String| said.replace(|letter: char| letter.is_ascii_digit(), "");
  assert_eq!(
    words(call(desk, tool, args).unwrap_err()),
    words(failure.to_string()),
    "{tool}"
  );
  (failure.why, failure.is_begun)
}

#[cfg_attr(windows, test)]
pub fn why_a_tool_failed_is_told_apart() {
  let shop = Shop::new("driven-fails");
  let desk = shop.desk(AgentOptions {
    patience: Duration::from_millis(200),
    ..options()
  });
  let [size, day, field] = ["Size", "Day", "Name"].map(|name| node(&desk, name));
  // What the agent asked for wrongly, with nothing done.
  for (tool, args) in [
    ("fly", json!({})),
    ("read", json!({ "page": 7 })),
    ("read", json!({ "part": 9 })),
    ("click", json!({})),
    ("click", json!({ "node": 9_999_999 })),
    ("choose", json!({ "node": 9_999_999, "option": "Large" })),
    ("choose", json!({ "node": size, "option": "Huge" })),
    ("type", json!({ "node": field })),
    ("key", json!({ "key": "hyper+a" })),
    ("scroll", json!({})),
    ("eval", json!({})),
    ("answer", json!({ "accept": true })),
  ] {
    assert_eq!(failed(&desk, tool, args.clone()), (Why::Other, false), "{tool} {args}");
  }
  // What broke off once something may have been done.
  for (tool, args) in [
    ("type", json!({ "node": day, "text": "tomorrow" })),
    (
      "eval",
      json!({ "script": "said.textContent = 'half'; throw Error('broken')" }),
    ),
    ("go", json!({ "address": "http://127.0.0.1:1/" })),
  ] {
    assert_eq!(failed(&desk, tool, args.clone()), (Why::Other, true), "{tool} {args}");
  }

  let refuses = shop.desk(AgentOptions {
    on_use: Arc::new(|wanted| wanted.reply.refuse()),
    ..options()
  });
  assert_eq!(failed(&refuses, "read", json!({})), (Why::NotAllowed, false));
  shop.page.take_over();
  assert_eq!(failed(&desk, "key", json!({ "key": "a" })), (Why::ByPerson, false));
  let failure = run(&desk, "key", json!({ "key": "a" })).unwrap_err();
  let words = "a person is working in this page. Go on in another, or try again later";
  assert_eq!(failure.to_string(), words);
  shop.page.give_back();
}

#[cfg_attr(windows, test)]
pub fn a_page_that_does_not_answer_is_told_apart() {
  let shop = Shop::new("driven-hangs");
  let with_limit = |limit: u64| {
    let mut options = options();
    options.settle.limit = Duration::from_secs(limit);
    shop.desk(options)
  };
  let (quick, patient) = (with_limit(1), with_limit(60));
  let never = runs(&patient, "eval", json!({ "script": "new Promise(() => {})" }));
  std::thread::sleep(Duration::from_millis(500));
  assert!(run(&quick, "eval", json!({ "script": "for (;;) {}" })).is_ok());
  let read = run(&quick, "read", json!({})).unwrap_err();
  let never = never.wait(Duration::from_secs(40)).unwrap_err();
  assert_eq!((read.why, read.is_begun), (Why::NoAnswer, false), "{read}");
  assert_eq!((never.why, never.is_begun), (Why::NoAnswer, true), "{never}");
  let words = "the page does not answer: a script holds it. Load it again, or go elsewhere";
  assert_eq!(read.to_string(), words);
  shop.page.stop();
}

struct Cursor {
  desk: Desk,
  asked: mpsc::Receiver<Press>,
}

impl Cursor {
  fn asks(&self, stage: &mut Stage) -> Press {
    stage.until("the app is asked", |_| self.asked.try_recv().ok())
  }
}

#[cfg_attr(windows, test)]
pub fn a_press_waits_for_the_apps_cursor() {
  let shop = Shop::new("driven-cursor");
  let page = &shop.page;
  let (told, asked) = mpsc::channel();
  let told = Mutex::new(told);
  let cursor = Cursor {
    asked,
    desk: shop.desk(AgentOptions {
      before_press: Some(Arc::new(move |press| told.lock().unwrap().send(press).unwrap())),
      rest: Duration::from_millis(600),
      ..options()
    }),
  };
  let desk = &cursor.desk;
  let (mut stage, _shown) = shop.stage();
  let [buy, far] = ["Buy", "Far"].map(|name| node(desk, name));
  let downs = || shop.eval("downs").as_u64().unwrap();
  // In physical pixels of the page, as `in_window` takes them.
  let is_on = |at: (i32, i32), name: &str| {
    let script = format!(
      "(() => {{ const box = [...document.querySelectorAll('button')].find(it => it.textContent === '{name}')
         .getBoundingClientRect(); const [x, y] = [{} / devicePixelRatio, {} / devicePixelRatio];
         return x > box.left && x < box.right && y > box.top && y < box.bottom }})()",
      at.0, at.1
    );
    shop.eval(&script) == true
  };

  let click = runs(desk, "click", json!({ "node": buy }));
  let press = cursor.asks(&mut stage);
  assert!(press.page == *page && is_on(press.at, "Buy"), "{:?}", press.at);
  let (x, y) = page.in_window(press.at);
  assert!(x > 0.0 && x < 100.0 && y > 0.0 && y < 40.0, "{x} {y}");
  std::thread::sleep(Duration::from_millis(400));
  assert!(
    click.is_waiting() && downs() == 0,
    "it is pressed before the cursor is there"
  );
  press.reply.allow();
  click.came(&mut stage).0.unwrap();
  assert_eq!((downs(), shop.eval("said.textContent")), (1, json!("bought")));
  assert!(cursor.asked.try_recv().is_err(), "it is asked twice");

  // One out of sight is brought there first, and a point is a point.
  let click = runs(desk, "click", json!({ "node": far }));
  let press = cursor.asks(&mut stage);
  assert!(
    is_on(press.at, "Far") && page.in_window(press.at).1 < 760.0,
    "{:?}",
    press.at
  );
  press.reply.allow();
  click.came(&mut stage).0.unwrap();
  assert_eq!(shop.eval("said.textContent"), "far");
  shop.eval("scrollTo(0, 0)");
  let click = runs(desk, "click", json!({ "x": 12, "y": 14 }));
  let press = cursor.asks(&mut stage);
  assert_eq!(page.in_window(press.at), (12.0, 14.0));
  press.reply.refuse();
  let refused = click.came(&mut stage).0.unwrap_err();
  assert_eq!((refused.why, refused.is_begun, downs()), (Why::NotAllowed, false, 1));
  assert_eq!(refused.to_string(), "the app did not allow this");

  // It went elsewhere meanwhile, and the cursor goes after it.
  let click = runs(desk, "click", json!({ "node": buy }));
  let press = cursor.asks(&mut stage);
  shop.eval("document.body.style.paddingTop = '200px'");
  press.reply.allow();
  let press = cursor.asks(&mut stage);
  assert!(is_on(press.at, "Buy") && press.at.1 > 200, "{:?}", press.at);
  press.reply.allow();
  click.came(&mut stage).0.unwrap();
  assert_eq!(downs(), 2);

  // A person came while it was on its way.
  let click = runs(desk, "click", json!({ "node": buy }));
  let press = cursor.asks(&mut stage);
  stage.press(700.0, 500.0, MouseButton::Left);
  press.reply.allow();
  let press = cursor.asks(&mut stage);
  assert_eq!((downs(), page.is_persons(Duration::from_millis(600))), (2, false));
  press.reply.allow();
  match click.came(&mut stage).0.unwrap() {
    Answer::Json(said) => assert_eq!(said["person_was_here"], true, "{said}"),
    other => panic!("{other:?}"),
  }
  assert_eq!(downs(), 3);
}

//! A person in a page an agent works in too. A window, where there is one, is past every monitor.
#![cfg(any(windows, target_os = "macos"))]
#![cfg_attr(target_os = "macos", allow(dead_code, reason = "run by `mac/main.rs`"))]

mod desk;

use std::{
  sync::{Arc, Mutex},
  time::{Duration, Instant},
};

use desk::{Shop, call, calls, common::within, node, options, stage::Stage};
use lurq::{
  app::events::{DraggedPaths, ImeEvent, MouseButton, ScrollPhase, TouchPhase},
  core::Effect,
};
use lurq_browser::{
  AtWork, Touch, WebPage,
  agent::{AgentOptions, Desk},
};
use serde_json::{Value, json};

const LONG: Duration = Duration::from_secs(3600);

/// What who watches `touched` finds each time it grew.
struct Kinds {
  heard: Arc<Mutex<Vec<Option<Touch>>>>,
  _watches: Effect,
}

impl Kinds {
  fn of(page: &WebPage) -> Self {
    let heard = Arc::<Mutex<Vec<_>>>::default();
    let (into, page) = (Arc::clone(&heard), page.clone());
    let watches = Effect::new(move || {
      if page.touched().get() > 0 {
        into.lock().unwrap().push(page.last_touch().get_untracked());
      }
    });
    Self {
      heard,
      _watches: watches,
    }
  }

  /// Since it was last asked.
  fn are(&self, kind: Touch, what: &str) {
    let heard = std::mem::take(&mut *self.heard.lock().unwrap());
    assert!(!heard.is_empty(), "{what} is not counted");
    assert!(heard.iter().all(|heard| *heard == Some(kind)), "{what}: {heard:?}");
  }
}

#[cfg_attr(windows, test)]
pub fn an_app_knows_that_a_person_is_in_a_page() {
  let shop = Shop::new("person-touches");
  let page = &shop.page;
  let (mut stage, _shown) = shop.stage();
  let touched = || page.touched().get_untracked();

  // Nothing of these is a person's.
  stage.tree.mouse_move(700.0, 300.0);
  stage.tree.mouse_move(720.0, 300.0);
  stage.pass();
  let desk = shop.desk(options());
  let does = |stage: &mut Stage, tool: &'static str, args| calls(&desk, tool, args).came(stage).0.unwrap();
  let [buy, name, size, far] = ["Buy", "Name", "Size", "Far"].map(|name| node(&desk, name));
  does(&mut stage, "click", json!({ "node": buy }));
  does(
    &mut stage,
    "type",
    json!({ "node": name, "text": "hat", "enter": true }),
  );
  does(&mut stage, "key", json!({ "key": "a" }));
  does(&mut stage, "choose", json!({ "node": size, "option": "Large" }));
  does(&mut stage, "scroll", json!({ "node": far }));
  does(&mut stage, "scroll", json!({ "down": -4000 }));
  does(&mut stage, "eval", json!({ "script": "field.blur()" }));
  page.press_key("a", "KeyA", Default::default());
  shop.eval("1");
  stage.pass();
  assert_eq!(
    (touched(), page.last_touch().get_untracked(), page.is_persons(LONG)),
    (0, None, false),
    "an agent is taken for a person"
  );

  let file = std::env::temp_dir().join("lurq-person.txt");
  let files = DraggedPaths::from_paths([file]);
  let (entered, dropped) = (files.clone(), files);
  type Does = Box<dyn FnOnce(&mut Stage)>;
  let all: [(&str, Touch, Does); 14] = [
    (
      "a press",
      Touch::Press,
      Box::new(|s| s.tree.mouse_down(700.0, 300.0, MouseButton::Left)),
    ),
    (
      "what is dragged by it",
      Touch::Press,
      Box::new(|s| s.tree.mouse_move(740.0, 320.0)),
    ),
    (
      "and goes on",
      Touch::Press,
      Box::new(|s| s.tree.mouse_move(760.0, 330.0)),
    ),
    (
      "its end",
      Touch::Press,
      Box::new(|s| s.tree.mouse_up(760.0, 330.0, MouseButton::Left)),
    ),
    (
      "a click",
      Touch::Press,
      Box::new(|s| s.press(500.0, 300.0, MouseButton::Left)),
    ),
    ("a key", Touch::Key, Box::new(|s| s.key("a"))),
    (
      "the wheel",
      Touch::Wheel,
      Box::new(|s| s.tree.wheel(700.0, 300.0, 0.0, -40.0, ScrollPhase::Scroll)),
    ),
    (
      "a finger",
      Touch::Finger,
      Box::new(|s| {
        s.tree.touch_event(1, TouchPhase::Start, 700.0, 300.0, None);
      }),
    ),
    (
      "a finger lifted",
      Touch::Finger,
      Box::new(|s| {
        s.tree.touch_event(1, TouchPhase::End, 700.0, 300.0, None);
      }),
    ),
    (
      "a file over it",
      Touch::Drag,
      Box::new(move |s| s.tree.file_drag_enter(entered, 700.0, 300.0)),
    ),
    (
      "a file that moves",
      Touch::Drag,
      Box::new(|s| s.tree.file_drag_over(720.0, 300.0)),
    ),
    (
      "a file dropped",
      Touch::Drag,
      Box::new(move |s| {
        s.tree.file_drop(dropped, 720.0, 300.0);
      }),
    ),
    (
      "a composition",
      Touch::Text,
      Box::new(|s| {
        s.tree.ime(ImeEvent::Preedit {
          text: "に".into(),
          cursor: None,
        })
      }),
    ),
    (
      "text of an input method",
      Touch::Text,
      Box::new(|s| s.tree.ime(ImeEvent::Commit("日本".into()))),
    ),
  ];
  let kinds = Kinds::of(page);
  for (what, kind, does) in all {
    does(&mut stage);
    stage.pass();
    kinds.are(kind, what);
    assert!(page.is_persons(LONG) && !page.is_persons(Duration::ZERO), "{what}");
  }

  // Over the page and not in it.
  let before = touched();
  page.take_over();
  assert!(page.is_persons(Duration::ZERO));
  assert_eq!(
    (touched(), page.last_touch().get_untracked()),
    (before, Some(Touch::Text))
  );
  page.give_back();
  assert!(!page.is_persons(Duration::ZERO));
  assert!(call(&desk, "list", json!({})).is_ok());
}

const BUSY: &str = "a person is working in this page. Go on in another, or try again later";
const REST: Duration = Duration::from_millis(1200);

/// An agent whose reads wait too.
fn discreet(patience: Duration) -> AgentOptions {
  AgentOptions {
    reads_wait: true,
    rest: REST,
    patience,
    ..options()
  }
}

#[cfg_attr(windows, test)]
pub fn a_page_taken_over_is_read_by_nobody() {
  let shop = Shop::new("person-reads");
  let page = &shop.page;
  let (hasty, patient) = (
    shop.desk(discreet(Duration::from_millis(200))),
    shop.desk(discreet(Duration::from_secs(20))),
  );
  let open = shop.desk(options());
  assert!(call(&hasty, "read", json!({})).is_ok());

  page.take_over();
  page.go(&format!("{}private", shop.site));
  assert!(within(10_000, || page.title().get_untracked() == "Letters of Ann"));
  let reads = [
    ("read", json!({})),
    ("look", json!({})),
    ("wait", json!({})),
    ("wait", json!({ "text": "Dear" })),
    ("log", json!({})),
    ("frames", json!({})),
    ("cookies", json!({})),
    ("storage", json!({})),
  ];
  for (tool, args) in reads.clone() {
    assert_eq!(call(&hasty, tool, args), Err(BUSY.to_owned()), "{tool}");
  }
  let hidden = json!({ "pages": [{ "page": 1, "waits_for": "the person" }] });
  assert_eq!(call(&hasty, "list", json!({})), Ok(hidden));
  // It is still theirs after the agent asked for something that nobody saw.
  let asked = call(&hasty, "ask_person", json!({ "text": "Sign in", "seconds": 1 })).unwrap_err();
  assert!(asked.contains("nobody"), "{asked}");
  assert_eq!(page.at_work().get_untracked(), AtWork::Person);
  assert!(call(&hasty, "read", json!({})).is_err());
  // Without the option all is as it was.
  for (tool, args) in reads {
    let said = call(&open, tool, args);
    assert!(said.is_ok(), "{tool}: {said:?}");
  }
  let list = call(&open, "list", json!({})).unwrap();
  assert_eq!(list["pages"][0]["title"], "Letters of Ann");

  let read = calls(&patient, "read", json!({}));
  std::thread::sleep(Duration::from_millis(500));
  assert!(read.is_waiting());
  page.give_back();
  let read = read.wait(Duration::from_secs(10)).unwrap();
  assert!(read["text"].as_str().unwrap().contains("Dear Ann"), "{read}");

  // What had begun before they took it over says nothing of it either.
  let wait = calls(&patient, "wait", json!({ "text": "signed in", "seconds": 40 }));
  let script = "new Promise(is => setTimeout(() => is(document.title), 1000))";
  let act = calls(&hasty, "eval", json!({ "script": script }));
  std::thread::sleep(Duration::from_millis(400));
  page.take_over();
  shop.eval("document.body.append('signed in')");
  let done = act.wait(Duration::from_secs(20)).unwrap();
  assert_eq!((&done["page"], &done["waits_for"]), (&json!(1), &json!("the person")));
  for kept in ["value", "title", "address"] {
    assert!(done[kept].is_null(), "{done}");
  }
  assert!(wait.is_waiting());
  page.give_back();
  assert_eq!(wait.wait(Duration::from_secs(10)).unwrap()["is_so"], true);
}

#[cfg_attr(windows, test)]
pub fn what_a_page_logged_while_it_was_a_persons_is_kept_from_an_agent() {
  let shop = Shop::new("person-log");
  let page = &shop.page;
  let (desk, open) = (shop.desk(discreet(Duration::from_secs(20))), shop.desk(options()));
  let logged = |desk: &Desk| call(desk, "log", json!({})).unwrap();
  let says = |said: &Value, what: &str| said["log"].as_str().unwrap().contains(what);
  shop.eval("console.log('early')");
  page.take_over();
  shop.eval("console.log('a letter'); fetch('/after-900'); 1");
  let heard = |what: &str| within(10_000, || says(&logged(&open), what));
  assert!(heard("a letter"));
  page.give_back();
  shop.eval("console.log('later')");
  // It ended once the page was the agent's again, and is of the person's time.
  assert!(heard("/after-900 → 200") && heard("later"));
  let said = logged(&desk);
  assert!(says(&said, "early") && says(&said, "later"), "{said}");
  assert!(!says(&said, "a letter") && !says(&said, "after-900"), "{said}");
  // The icon of the site may be asked for meanwhile too.
  assert!(said["withheld"].as_u64() >= Some(2), "{said}");
  assert!(logged(&open)["withheld"].is_null());

  let (mut stage, _shown) = shop.stage();
  let mark = page.journal().mark();
  let pressed = Instant::now();
  stage.press(700.0, 300.0, MouseButton::Left);
  shop.eval("console.log('by their press')");
  assert!(heard("by their press"));
  for tool in ["log", "read", "look", "frames"] {
    let (said, at) = calls(&desk, tool, json!({ "since": mark })).came(&mut stage);
    let said = said.unwrap();
    assert!(at - pressed >= REST, "{tool}: {:?}", at - pressed);
    assert!(tool != "log" || !says(&said, "by their press"), "{said}");
  }
  shop.eval("console.log('by the agent')");
  assert!(heard("by the agent") && says(&logged(&desk), "by the agent"));

  // While they do what it asked of them, it is told nothing of the page.
  let sign_in = |seconds: u64| calls(&desk, "ask_person", json!({ "text": "Sign in", "seconds": seconds }));
  let asked = sign_in(1).came(&mut stage).0.unwrap();
  assert!(
    asked["done"] == false && !asked["next"].is_null() && asked["title"].is_null(),
    "{asked}"
  );
  let asked = sign_in(30);
  shop.eval("console.log('a password')");
  assert!(heard("a password"));
  page.give_back();
  let asked = asked.came(&mut stage).0.unwrap();
  assert_eq!((&asked["done"], &asked["title"]), (&json!(true), &json!("Shop")));
  assert!(!says(&logged(&desk), "a password"));
}

const WANTS: &str = "The agent wants to go on in this page";

/// On macOS the page itself says when a request began, and may have a clock of its own: here `performance` is an hour
/// behind. What the page's script tells has it (`fetch`), and not what the browser's own tells (a picture).
#[cfg_attr(windows, test)]
pub fn a_page_whose_clock_is_behind_tells_an_agent_no_more() {
  let shop = Shop::new("person-clock");
  let page = &shop.page;
  let (desk, open) = (shop.desk(discreet(Duration::from_secs(20))), shop.desk(options()));
  let says = |desk: &Desk, what: &str| {
    let said = call(desk, "log", json!({})).unwrap();
    said["log"].as_str().unwrap().contains(what)
  };
  let heard = |what: &str| within(10_000, || says(&open, what));
  shop.eval("Object.defineProperty(performance, 'timeOrigin', { value: performance.timeOrigin - 3600e3 }); 1");
  page.take_over();
  shop.eval("fetch('/after-900'); pictured = new Image(); pictured.src = '/after-901'; 1");
  // A picture is asked for some milliseconds after it was given its address.
  std::thread::sleep(Duration::from_millis(100));
  page.give_back();
  assert!(heard("/after-900") && heard("/after-901"));
  for theirs in ["after-900", "after-901"] {
    assert!(!says(&desk, theirs), "{theirs} is told");
  }
  shop.eval("fetch('/after-1'); 1");
  assert!(
    heard("/after-1 ") && says(&desk, "/after-1 "),
    "what is the agent's is kept from it"
  );
}

#[cfg_attr(windows, test)]
pub fn an_agent_asks_to_go_on_in_a_page_that_was_taken_over() {
  let shop = Shop::new("person-asked");
  let page = &shop.page;
  let (mut stage, shown) = shop.stage();
  let of = |patience: u64| {
    shop.desk(AgentOptions {
      patience: Duration::from_millis(patience),
      rest: Duration::from_millis(200),
      ..options()
    })
  };
  let (desk, hasty) = (of(20_000), of(300));
  let buy = json!({ "node": node(&desk, "Buy") });
  let downs = || shop.eval("downs");
  let is_gone = |stage: &mut Stage| {
    stage.until("the message is gone", |stage| stage.says(WANTS).is_none().then_some(()));
    assert!(!page.agent_wants().get_untracked());
  };

  page.take_over();
  // Reading takes nothing from the person.
  assert!(calls(&desk, "read", json!({})).came(&mut stage).0.is_ok());
  assert!(!page.agent_wants().get_untracked() && stage.says(WANTS).is_none());

  let click = calls(&desk, "click", buy.clone());
  stage.until("it asks", |stage| stage.says(WANTS));
  assert!(page.agent_wants().get_untracked() && click.is_waiting());
  let touched = page.touched().get_untracked();
  stage.press_what_says("Block");
  let refused = click.came(&mut stage).0.unwrap_err();
  assert!(refused.contains("keeps this page"), "{refused}");
  is_gone(&mut stage);
  assert_eq!((page.at_work().get_untracked(), downs()), (AtWork::Person, json!(0)));
  assert_eq!(
    page.touched().get_untracked(),
    touched,
    "the answer is taken for work there"
  );

  // Once is enough, whatever it tries.
  for (tool, args) in [("click", buy.clone()), ("ask_person", json!({ "text": "Please" }))] {
    let again = calls(&desk, tool, args).came(&mut stage).0.unwrap_err();
    assert!(again.contains("keeps this page"), "{tool}: {again}");
    assert!(stage.says(WANTS).is_none() && stage.says("Please").is_none(), "{tool}");
  }

  // Its patience ends, and the page is the person's still.
  page.take_over();
  let late = calls(&hasty, "click", buy.clone()).came(&mut stage).0;
  assert_eq!(late, Err(BUSY.to_owned()));
  is_gone(&mut stage);
  assert_eq!((page.at_work().get_untracked(), downs()), (AtWork::Person, json!(0)));

  let click = calls(&desk, "click", buy);
  stage.press_what_says("Allow");
  click.came(&mut stage).0.unwrap();
  is_gone(&mut stage);
  assert_eq!(downs(), 1);

  // Nor is it the agent's for a question that nobody saw.
  page.take_over();
  shown.set(None);
  let is_unseen = |_: &mut Stage| {
    let asked = call(&desk, "ask_person", json!({ "text": "Sign in", "seconds": 0 }));
    asked.err().filter(|why| why.contains("nobody"))
  };
  stage.until("nobody sees it", is_unseen);
  assert_eq!(page.at_work().get_untracked(), AtWork::Person);
}

#[cfg_attr(windows, test)]
pub fn what_is_done_in_what_lurq_draws_over_a_page_is_done_there() {
  let shop = Shop::new("person-over");
  let page = &shop.page;
  let (mut stage, _shown) = shop.stage();
  let touched = || page.touched().get_untracked();
  // The arrow of a list, and the little calendar of a date.
  let end_of = |name: &str| {
    let at = shop.eval(&format!(
      "(at => [at.right - 14, (at.top + at.bottom) / 2])\
       (document.querySelector('[aria-label={name}]').getBoundingClientRect())"
    ));
    let side = |side: usize| at[side].as_f64().unwrap() as f32;
    (side(0), side(1))
  };
  let kinds = Kinds::of(page);
  let counts = |stage: &mut Stage, what: &str, kind: Touch, does: &dyn Fn(&mut Stage)| {
    kinds.heard.lock().unwrap().clear();
    does(stage);
    stage.pass();
    kinds.are(kind, what);
  };

  let (x, y) = end_of("Size");
  stage.press(x, y, MouseButton::Left);
  // It opens with a motion.
  let still = |stage: &mut Stage| {
    let first = stage.says("Large")?;
    std::thread::sleep(Duration::from_millis(60));
    stage.pass();
    stage.says("Large").filter(|at| *at == first)
  };
  let (over, under) = stage.until("the list is open", still);
  // It is there, and nobody does anything.
  let before = touched();
  stage.tree.mouse_move(over, under);
  stage.pass();
  assert_eq!(touched(), before);
  counts(&mut stage, "a key", Touch::Key, &|stage| stage.key("End"));
  counts(&mut stage, "the wheel", Touch::Wheel, &|stage| {
    stage.tree.wheel(over, under, 0.0, -10.0, ScrollPhase::Scroll);
  });
  counts(&mut stage, "what is chosen", Touch::Press, &|stage| {
    stage.press_what_says("Large");
  });
  let size = "document.querySelector('select').value";
  assert!(within(5000, || shop.eval(size) == "Large"));

  let (x, y) = end_of("Day");
  stage.press(x, y, MouseButton::Left);
  counts(&mut stage, "a day", Touch::Press, &|stage| {
    stage.press_what_says("Today");
  });
  let day = "document.querySelector('[aria-label=Day]').value.length";
  assert!(within(5000, || shop.eval(day) == 10));

  shop.eval("setTimeout(() => { answered = confirm('Sure?') }, 0)");
  stage.until("it asks", |stage| stage.says("Sure?"));
  counts(&mut stage, "the answer", Touch::Press, &|stage| {
    stage.press_what_says("OK");
  });
  assert!(within(5000, || shop.eval("answered") == true));

  // lurq makes a press of a finger's tap.
  shop.eval("setTimeout(() => { answered = confirm('Once more?') }, 0)");
  stage.until("it asks again", |stage| stage.says("Once more?"));
  let (x, y) = stage.until("its button is still", |stage| {
    let first = stage.says("Cancel")?;
    std::thread::sleep(Duration::from_millis(60));
    stage.pass();
    stage.says("Cancel").filter(|at| *at == first)
  });
  counts(&mut stage, "a finger", Touch::Finger, &|stage| {
    stage.tree.finger(1, TouchPhase::Start, x, y, None);
    stage.tree.finger(1, TouchPhase::End, x, y, None);
  });
  assert!(within(5000, || shop.eval("answered") == false));
}

#[cfg_attr(windows, test)]
pub fn a_cards_number_is_told_nowhere() {
  let shop = Shop::new("person-card");
  let desk = shop.desk(options());
  shop.eval(
    "document.body.insertAdjacentHTML('afterbegin', '<input id=card autocomplete=cc-number aria-label=Card>\
     <input id=cvc autocomplete=\"billing cc-csc\" aria-label=CVC><output id=shown></output>'); \
     card.value = '4111 1111 1111 1111'; cvc.value = '737'; \
     shown.textContent = 'Pay by 4111-1111-1111-1111, or by 4111111111111111'; 1",
  );
  let read = call(&desk, "read", json!({})).unwrap();
  let read = read["text"].as_str().unwrap();
  assert!(read.contains("Pay by •••, or by •••"), "{read}");
  for secret in ["4111", "737"] {
    assert!(!read.contains(secret), "{secret}: {read}");
  }
  let look = call(&desk, "look", json!({})).unwrap_err();
  assert!(look.contains("no picture"), "{look}");
  shop.eval("[card, cvc, shown].forEach(at => at.remove()); 1");
  assert!(call(&desk, "look", json!({})).is_ok());
}

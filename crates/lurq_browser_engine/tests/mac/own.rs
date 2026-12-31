//! What is of macOS alone.

#[path = "../common/mod.rs"]
mod common;

use std::time::{Duration, Instant};

use common::{Folder, eval, mouse, open_scaled, open_with, press_with, priority, process_at, site, start, within};
use lurq_browser_engine::{Button, Error, Finger, Input, Life, Modifiers, Mouse, PageEvent, PageOptions};
use serde_json::json;

/// What a page is told of the pointer: where, the button, those held, how many clicks, and the keys held.
const TOLD: &str = "told = []; document.body.style.height = '5000px';
for (const name of ['mousemove', 'mousedown', 'mouseup', 'click', 'auxclick', 'dblclick', 'contextmenu', 'wheel'])
  addEventListener(name, event => {
    if (name === 'contextmenu') event.preventDefault();
    const keys = ['shiftKey', 'altKey', 'ctrlKey', 'metaKey'].filter(key => event[key]).length;
    told.push([name, event.clientX, event.clientY, event.button, event.buttons, event.detail, keys].join(' '));
  }, { passive: true });
document.documentElement.addEventListener('mouseleave', () => told.push('left'));";

pub fn the_pointer_a_finger_and_a_pen_reach_the_page() {
  let folder = Folder::new("pointer");
  let engine = start(&folder);
  let (page, _events) = open_scaled(&engine, &site(), PageOptions::default());
  eval(&page, TOLD);
  let told = |wanted: &[&str]| {
    let all = format!("told.length >= {}", wanted.len());
    within(2000, || eval(&page, &all) == true);
    assert_eq!(eval(&page, "told.splice(0)"), json!(wanted));
  };
  // The page has two CSS pixels for three of its own.
  let (at, by) = ((60, 90), (66, 96));
  mouse(&page, at, None, Mouse::Move);
  told(&["mousemove 40 60 0 0 0 0"]);
  let press = |button, double| {
    mouse(&page, at, Some(button), Mouse::Down { button, double });
    mouse(&page, by, Some(button), Mouse::Move);
    mouse(&page, by, None, Mouse::Up { button });
  };
  press(Button::Left, false);
  told(&[
    "mousedown 40 60 0 1 1 0",
    "mousemove 44 64 0 1 0 0",
    "mouseup 44 64 0 0 1 0",
    "click 44 64 0 0 1 0",
  ]);
  press(Button::Left, true);
  told(&[
    "mousedown 40 60 0 1 2 0",
    "mousemove 44 64 0 1 0 0",
    "mouseup 44 64 0 0 2 0",
    "click 44 64 0 0 2 0",
    "dblclick 44 64 0 0 2 0",
  ]);
  std::thread::sleep(Duration::from_millis(600));
  press(Button::Middle, false);
  told(&[
    "mousedown 40 60 1 4 1 0",
    "mousemove 44 64 1 4 0 0",
    "mouseup 44 64 1 0 1 0",
    "auxclick 44 64 1 0 1 0",
  ]);
  std::thread::sleep(Duration::from_millis(600));
  press(Button::Right, false);
  told(&[
    "mousedown 40 60 2 2 1 0",
    "contextmenu 40 60 2 2 0 0",
    "mousemove 44 64 2 2 0 0",
    "mouseup 44 64 2 0 1 0",
    "auxclick 44 64 2 0 1 0",
  ]);

  let all = Modifiers {
    shift: true,
    ctrl: true,
    alt: true,
    meta: true,
  };
  page.input(Input::Mouse {
    x: 90,
    y: 90,
    held: None,
    modifiers: all,
    what: Mouse::Move,
  });
  told(&["mousemove 60 60 0 0 0 4"]);
  mouse(&page, (90, 120), None, Mouse::Wheel { x: 0, y: -120 });
  told(&["wheel 60 80 0 0 0 0"]);
  assert!(
    within(2000, || eval(&page, "scrollY") == 100),
    "{}",
    eval(&page, "scrollY")
  );
  eval(&page, "scrollTo(0, 0); told.length = 0");
  mouse(&page, (90, 120), None, Mouse::Leave);
  told(&["left"]);

  let touch = |(x, y): (i32, i32), pen, what| {
    let (id, pressure) = (1, None);
    page.input(Input::Touch {
      x,
      y,
      id,
      pen,
      pressure,
      what,
    });
  };
  touch((150, 150), false, Finger::Down);
  touch((150, 150), false, Finger::Up);
  told(&[
    "mousemove 100 100 0 0 0 0",
    "mousedown 100 100 0 1 1 0",
    "mouseup 100 100 0 0 1 0",
    "click 100 100 0 0 1 0",
  ]);
  touch((150, 150), false, Finger::Down);
  touch((150, 90), false, Finger::Move);
  touch((150, 60), false, Finger::Move);
  touch((150, 60), false, Finger::Up);
  assert!(
    within(2000, || eval(&page, "scrollY") == 60),
    "{}",
    eval(&page, "scrollY")
  );
  std::thread::sleep(Duration::from_millis(600));
  // The page is under the pointer elsewhere now, and is told so.
  eval(&page, "told.length = 0");
  touch((150, 150), true, Finger::Down);
  touch((180, 150), true, Finger::Move);
  touch((180, 150), true, Finger::Up);
  told(&[
    "mousedown 100 100 0 1 1 0",
    "mousemove 120 100 0 1 0 0",
    "mouseup 120 100 0 0 1 0",
    "click 120 100 0 0 1 0",
  ]);
}

pub fn a_script_gives_its_value_at_once() {
  const STRICT: &str = "<meta http-equiv=content-security-policy content=\"script-src 'none'\">text";
  let folder = Folder::new("eval");
  let engine = start(&folder);
  let site = common::site_with(&[("/strict", STRICT)]);
  for path in ["", "strict"] {
    let (page, _events) = open_with(&engine, &format!("{site}{path}"), PageOptions::default());
    let given =
      |script: &str, value: serde_json::Value| assert_eq!(page.eval(script).wait(), Ok(value), "{path} {script}");
    given("[1, 'two', { three: null }]", json!([1, "two", { "three": null }]));
    given("Promise.resolve(5)", json!(5));
    given("undefined", json!(null));
    given("window.a = 1; window.a + 1", json!(2));
    let thrown = |script: &str, says: &str| {
      let said = page.eval(script).wait();
      assert!(
        matches!(&said, Err(Error::Refused(why)) if why.contains(says)),
        "{path} {script}: {said:?}"
      );
    };
    thrown("nope.nope", "ReferenceError");
    thrown("Promise.reject(new Error('no'))", "no");
    thrown("JSON.parse('{')", "SyntaxError");
    // What a script sets off does not keep its answer.
    let from = Instant::now();
    given(
      "setTimeout(() => { const from = Date.now(); while (Date.now() - from < 700) {} }, 0) > 0",
      json!(true),
    );
    assert!(
      from.elapsed() < Duration::from_millis(400),
      "{path}: {:?}",
      from.elapsed()
    );
    // One at work as the page falls.
    let works = page.eval("(() => { const from = Date.now(); while (Date.now() - from < 3000) {} })()");
    std::thread::sleep(Duration::from_millis(300));
    common::crash_at(&format!("{site}{path}"));
    assert_eq!(works.wait(), Err(Error::Crashed), "{path}");
  }
}

/// Before macOS 27 the system has an address encoded that is so already.
pub fn an_address_comes_to_the_page_as_it_was_given() {
  let folder = Folder::new("address");
  let engine = start(&folder);
  let sees = |address: &str, script: &str, wanted: serde_json::Value| {
    let (page, _events) = open_with(&engine, address, PageOptions::default());
    let is = eval(&page, "location.href");
    assert_eq!(eval(&page, script), wanted, "{address} is {is}");
  };
  let page = "[document.body.textContent, location.hash]";
  sees(
    "data:text/html;charset=utf-8,<i>a%25b?c</i>é#d#e",
    page,
    json!(["a%b?cé", "#d#e"]),
  );
  sees("data:text/html,%3Ci%3Ea?b%3C/i%3E#d", page, json!(["a?b", "#d"]));
  sees("data:text/html,<i>50%25?</i>", page, json!(["50%?", ""]));
  sees("data:text/html,<i>plain</i>#d", page, json!(["plain", "#d"]));
  let site = site();
  let whole = "location.pathname + location.search + location.hash";
  sees(
    &format!("{site}a|b%20c?d=<%25>#e f"),
    whole,
    json!("/a|b%20c?d=%3C%25%3E#e%20f"),
  );
}

/// What `lurq_browser` does for an agent, by the engine alone.
pub fn an_agent_reads_every_frame_and_sees_all_of_the_page() {
  static PAGES: [(&str, &str); 2] = [
    (
      "/tall",
      "<body style='margin:0;background:rgb(200,0,0)'><div style='height:2000px'></div><div style='height:1000px;background:rgb(0,0,200)'></div><iframe src=/in></iframe>",
    ),
    (
      "/in",
      "<button onclick=\"parent.pressed = 1\" style='width:200px;height:100px'>within</button>",
    ),
  ];
  let folder = Folder::new("agent");
  let engine = start(&folder);
  let site = common::site_with(&PAGES);
  let (page, _events) = open_scaled(&engine, &format!("{site}tall"), PageOptions::default());
  let frames = page.frames().wait().unwrap();
  assert_eq!(frames.len(), 2);
  let told = |frame: &str| {
    page
      .ask_frame(frame, "[location.pathname, typeof window.pressed]")
      .wait()
      .unwrap()
  };
  assert_eq!(
    (told(&frames[0]), told(&frames[1])),
    (json!(["/tall", "undefined"]), json!(["/in", "undefined"]))
  );

  // Of the frame's header: its width and height.
  let sides = |picture: Vec<u8>| {
    let at = picture.windows(2).position(|of| of == [0xff, 0xc0]).unwrap();
    let two = |from: usize| u16::from_be_bytes([picture[at + from], picture[at + from + 1]]);
    (two(7), two(5))
  };
  let tall = eval(&page, "document.documentElement.scrollHeight").as_u64().unwrap() as u16;
  assert_eq!(sides(page.picture(None).wait().unwrap()), (853, 480));
  assert_eq!(sides(page.picture(Some(8000.0)).wait().unwrap()), (853, tall));
  assert_eq!(sides(page.picture(Some(1000.0)).wait().unwrap()), (853, 1000));

  assert_eq!(page.load(&format!("{site}in")).wait(), Ok(Ok(())));
  // No one may go to such a port, and no one is at the other.
  let free = std::net::TcpListener::bind("127.0.0.1:0")
    .unwrap()
    .local_addr()
    .unwrap();
  for nowhere in ["http://127.0.0.1:1/".to_owned(), format!("http://{free}/")] {
    let why = page.load(&nowhere).wait();
    assert!(matches!(&why, Ok(Err(why)) if !why.is_empty()), "{nowhere}: {why:?}");
    assert!(
      within(3000, || eval(&page, "location.href") == *nowhere),
      "{}",
      eval(&page, "location.href")
    );
  }
}

/// WebKit ends no process that hangs. One that owes the app an answer would go before others for as long as the app runs.
pub fn a_page_that_hangs_on_a_press_is_told_of_and_gives_way_once_left() {
  let folder = Folder::new("left");
  let engine = start(&folder);
  let site = site();
  let (page, heard) = open_scaled(&engine, &site, PageOptions::default());
  let process = process_at(&site);
  eval(&page, "addEventListener('mousedown', () => { while (true) {} })");
  press_with(&page, (20, 20), Button::Left);
  // As `lurq_browser` does after each press.
  let _caret = page.caret();
  while heard.recv_timeout(Duration::from_secs(20)).unwrap() != PageEvent::Life(Life::Stuck) {}
  page.go(&format!("{site}else"));
  assert!(within(5000, || eval(&page, "location.pathname") == "/else"));
  // It was made anew, and says so before its document.
  let mut came = heard
    .try_iter()
    .filter(|event| matches!(event, PageEvent::Ready | PageEvent::Document));
  assert_eq!(came.next(), Some(PageEvent::Ready));
  let is_last = || priority(process).is_none_or(|priority| priority < 10);
  assert!(within(5000, is_last), "it goes before others: {:?}", priority(process));
}

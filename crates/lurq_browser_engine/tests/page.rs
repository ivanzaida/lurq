//! Needs the machine's WebView2 or WebKit. No window is seen.
#![cfg(any(windows, target_os = "macos"))]
#![cfg_attr(target_os = "macos", allow(dead_code, reason = "run by `mac/main.rs`"))]

mod common;
#[path = "common/frames.rs"]
mod frames;

use std::{
  sync::{Arc, mpsc},
  time::{Duration, Instant},
};

use common::{COMMAND, Folder, crash, kill_browser, kill_gpu_process, kill_its_children};
use frames::{Shared, Sink, UNSEEN};
use lurq_browser_engine::{Button, Engine, Input, Key, Life, Modifiers, Mouse, Page, PageEvent, PageOptions};
#[cfg(windows)]
use serde_json::json;

const PAGE: &str = "data:text/html,<body style='margin:0;height:4000px;background:rgb(200,0,0)'><input id=i \
  style='position:fixed;top:300px;left:10px'><script>onmousedown=()=>document.body.style.background='rgb(0,200,0)';\
  onmouseup=()=>document.body.style.background='rgb(200,0,0)';i.oninput=()=>document.title=i.value</script>";

struct Open {
  shared: Arc<Shared>,
  page: Page,
  events: mpsc::Receiver<PageEvent>,
  _engine: Engine,
  folder: Folder,
}

fn open(name: &str, address: &str) -> Open {
  open_sized(name, address, (640, 480))
}

fn open_sized(name: &str, address: &str, size: (u32, u32)) -> Open {
  open_with(name, address, size, PageOptions::default())
}

fn open_with(name: &str, address: &str, size: (u32, u32), options: PageOptions) -> Open {
  let folder = Folder::new(name);
  let engine = common::start(&folder);
  let shared = Shared::new(size);
  let (told, events) = mpsc::channel();
  let page = engine.open(address, options, Arc::new(Sink(Arc::clone(&shared))), move |event| {
    drop(told.send(event))
  });
  let open = Open {
    shared,
    page,
    events,
    _engine: engine,
    folder,
  };
  open.until(|event| *event == PageEvent::Loading(false));
  open
}

impl Open {
  fn until_drawn(&self) {
    let from = Instant::now();
    while self.shared.newest().is_none() {
      assert!(from.elapsed() < Duration::from_secs(5), "nothing is drawn");
      std::thread::sleep(Duration::from_millis(1));
    }
  }

  fn until(&self, wanted: impl Fn(&PageEvent) -> bool) -> PageEvent {
    let mut heard = Vec::new();
    loop {
      match self.events.recv_timeout(common::STARTS) {
        Ok(event) if wanted(&event) => return event,
        Ok(PageEvent::Life(Life::Failed(why))) => panic!("{why}"),
        Ok(event) => heard.push(event),
        Err(_) => panic!("not told; heard {heard:?}"),
      }
    }
  }

  fn mouse(&self, x: i32, y: i32, held: Option<Button>, what: Mouse) {
    self.page.input(Input::Mouse {
      x,
      y,
      held,
      modifiers: Modifiers::default(),
      what,
    });
  }

  /// How long the page took to turn green.
  fn press(&self, at: (u32, u32)) -> Duration {
    let (x, y) = (at.0 as i32, at.1 as i32);
    let down = Mouse::Down {
      button: Button::Left,
      double: false,
    };
    self.mouse(x, y, None, Mouse::Move);
    self.mouse(x, y, Some(Button::Left), down);
    let took = self.shared.wait_for(at, GREEN, Duration::from_secs(2));
    self.mouse(x, y, None, Mouse::Up { button: Button::Left });
    self.shared.wait_for(at, RED, Duration::from_secs(2));
    took
  }

  fn eval(&self, script: &str) -> serde_json::Value {
    common::eval(&self.page, script)
  }
}

const RED: [u8; 3] = [200, 0, 0];
const GREEN: [u8; 3] = [0, 200, 0];

#[cfg_attr(windows, test)]
pub fn a_page_is_drawn_takes_input_and_is_driven() {
  let open = open("input", PAGE);
  open.shared.wait_for((320, 100), RED, Duration::from_secs(5));

  open.press((320, 100));

  open.eval("i.focus()");
  for (key, code) in [("П", "KeyG"), ("і", "KeyS")] {
    for down in [true, false] {
      open.page.input(Input::Key(Key {
        key: key.into(),
        code: code.into(),
        down,
        modifiers: Modifiers::default(),
      }));
    }
  }
  open.page.input(Input::Composition("に".into()));
  open.page.input(Input::Text("日本".into()));
  open.until(|event| *event == PageEvent::Title("Пі日本".into()));

  open.mouse(320, 100, None, Mouse::Wheel { x: 0, y: -240 });
  let from = Instant::now();
  while open.eval("scrollY").as_f64().unwrap() < 100.0 {
    assert!(from.elapsed() < Duration::from_secs(3), "the wheel scrolled nothing");
  }
}

#[cfg_attr(windows, test)]
pub fn the_keys_edit_as_in_a_browser() {
  let open = open("edit", PAGE);
  open.eval("i.value='one two'; i.focus()");
  let press = |key: &str, code: &str, modifiers| {
    for down in [true, false] {
      open.page.input(Input::Key(Key {
        key: key.into(),
        code: code.into(),
        down,
        modifiers,
      }));
    }
    std::thread::sleep(Duration::from_millis(50));
    open.eval("[i.value, i.selectionStart, i.selectionEnd].join()")
  };
  let plain = Modifiers::default();
  assert_eq!(press("End", "End", plain), "one two,7,7");
  assert_eq!(press("Backspace", "Backspace", plain), "one tw,6,6");
  assert_eq!(press("a", "KeyA", COMMAND), "one tw,0,6");
  assert_eq!(press("Delete", "Delete", plain), ",0,0");
}

#[cfg_attr(windows, test)]
pub fn a_page_follows_the_size_of_its_box() {
  let open = open("size", PAGE);
  open.shared.wait_for((600, 470), RED, Duration::from_secs(5));
  *open.shared.size.lock().unwrap() = (900, 700);
  open.page.look();
  let took = open.shared.wait_for((860, 690), RED, Duration::from_secs(3));
  println!("a new size is drawn in {took:?}");
  assert_eq!(
    open.eval("[innerWidth, innerHeight, devicePixelRatio].join()"),
    "900,700,1"
  );
}

#[cfg_attr(windows, test)]
pub fn a_page_seen_again_is_drawn_as_it_is_now() {
  let open = open("seen", PAGE);
  open.shared.wait_for((600, 470), RED, Duration::from_secs(5));
  let see = |size| {
    *open.shared.size.lock().unwrap() = size;
    open.page.look();
  };
  see(UNSEEN);
  std::thread::sleep(Duration::from_millis(500));
  let before = open.page.frame_stats();
  open.eval("document.body.style.background = 'rgb(0,200,0)'");
  std::thread::sleep(Duration::from_millis(300));
  assert_eq!(open.page.frame_stats(), before);
  see((640, 480));
  let took = open.shared.wait_for((600, 470), GREEN, Duration::from_secs(3));
  println!("a page seen again is drawn in {took:?}");
}

#[cfg_attr(windows, test)]
pub fn a_page_that_fell_is_drawn_again() {
  let open = open("fell", PAGE);
  let green = || {
    open.eval("document.body.style.background = 'rgb(0,200,0)'");
    open.shared.wait_for((600, 470), GREEN, Duration::from_secs(5));
  };
  green();
  crash(&open.page);
  let took = open.shared.wait_for((600, 470), RED, Duration::from_secs(5));
  println!("a page that crashed is drawn again in {took:?}");
  green();
  kill_browser(&open.folder);
  let took = open.shared.wait_for((600, 470), RED, Duration::from_secs(8));
  println!("a page whose browser was killed is drawn again in {took:?}");
}

#[cfg_attr(windows, test)]
pub fn a_page_outlives_the_process_that_draws_it() {
  let open = open("gpu", PAGE);
  open.shared.wait_for((600, 470), RED, Duration::from_secs(5));
  for kill in [kill_gpu_process, kill_its_children] {
    kill(&open.folder);
    for (name, color) in [("rgb(0,200,0)", GREEN), ("rgb(200,0,0)", RED)] {
      // What is asked as it falls is answered so, and right after there may be no body yet.
      let script = format!("document.body.style.background = '{name}'");
      let is_back = common::within(30_000, || open.page.eval(&script).wait().is_ok());
      assert!(is_back, "{:?}", open.events.try_iter().collect::<Vec<_>>());
      let took = open.shared.wait_for((600, 470), color, Duration::from_secs(15));
      println!("drawn again in {took:?}");
    }
    std::thread::sleep(Duration::from_millis(700));
    let still = open
      .shared
      .newest()
      .map(|frame| open.shared.colors(&frame, &[(600, 470)])[0]);
    let is_red = |color: [u8; 3]| color.iter().zip(RED).all(|(a, b)| a.abs_diff(b) <= 2);
    assert!(still.is_some_and(is_red), "{still:?}");
  }
}

#[cfg_attr(windows, test)]
pub fn a_page_has_the_background_and_the_frame_rate_it_is_given() {
  let options = PageOptions {
    background: [10, 20, 30],
    frame_rate: Some(30.0),
    ..Default::default()
  };
  let address = "data:text/html,<div id=d style='position:fixed;width:9px;height:9px;background:blue'></div><script>n=0;f=()=>{\
                 d.style.left=(n++%25500)+'px';requestAnimationFrame(f)};f()</script>";
  let open = open_with("options", address, (640, 480), options);
  open.shared.wait_for((320, 300), [10, 20, 30], Duration::from_secs(5));
  let before = open.page.frame_stats().shown;
  std::thread::sleep(Duration::from_secs(2));
  let rate = (open.page.frame_stats().shown - before) as f64 / 2.0;
  println!("asked for 30 frames a second, got {rate:.0}");
  assert!((20.0..=33.0).contains(&rate));
}

/// On macOS the window of a page has one point on the screen, and this is as far from it as can be.
#[cfg(target_os = "macos")]
pub fn the_least_change_is_seen_though_nothing_else_moves() {
  let address = "data:text/html,<div id=d style='position:fixed;right:0;bottom:0;width:2px;height:2px'></div><script>n=0;\
                 f=()=>{d.style.background=n++%252?'blue':'red';requestAnimationFrame(f)};f()</script>";
  let open = open("least", address);
  open
    .shared
    .wait_for((320, 300), [255, 255, 255], Duration::from_secs(5));
  // White is the window, too, before there is a page.
  assert!(common::within(5000, || open.page.eval("n").wait().is_ok()));
  let drawn = || common::eval(&open.page, "n").as_u64().unwrap();
  let (first, before) = (drawn(), open.page.frame_stats().shown);
  std::thread::sleep(Duration::from_secs(1));
  let (drawn, shown) = (drawn() - first, open.page.frame_stats().shown - before);
  println!("the page drew {drawn}, shown {shown}");
  assert!(shown * 4 >= drawn * 3, "{shown} of {drawn}");
}

const SIZES: [(u32, u32); 3] = [(640, 480), (1920, 1080), (3840, 2160)];

#[cfg_attr(windows, test)]
pub fn an_animation_keeps_the_pace_of_the_display() {
  // Every pixel changes in every frame.
  let address = "data:text/html,<body style='margin:0'><script>n=0;f=()=>{document.body.style.background=\
                 'rgb('+(n%25256)+',90,200)';n++;requestAnimationFrame(f)};f()</script>";
  for size in SIZES {
    let open = open_sized(&format!("pace-{}", size.0), address, size);
    std::thread::sleep(Duration::from_secs(1));
    let (before, drawn) = (open.page.frame_stats(), open.eval("n").as_f64().unwrap());
    let from = Instant::now();
    std::thread::sleep(Duration::from_secs(3));
    let (after, drew) = (open.page.frame_stats(), open.eval("n").as_f64().unwrap());
    let seconds = from.elapsed().as_secs_f64();
    let shown = (after.shown - before.shown) as f64 / seconds;
    println!(
      "{size:?} a second: the page drew {:.0}, the compositor gave {:.0}, shown {shown:.0}",
      (drew - drawn) / seconds,
      (after.captured - before.captured) as f64 / seconds,
    );
    // GitHub's machines have no graphics card, and its Macs are not machines of their own.
    let least = match std::env::var_os("CI") {
      Some(_) if cfg!(target_os = "macos") => 10.0,
      Some(_) => 25.0,
      None => 50.0,
    };
    assert!(shown > least);
  }
}

#[cfg_attr(windows, test)]
pub fn a_press_is_seen_soon_at_every_size() {
  for size in SIZES {
    let open = open_sized(&format!("press-{}", size.0), PAGE, size);
    let at = (size.0 / 2, size.1 / 2);
    open.shared.wait_for(at, RED, Duration::from_secs(5));
    let mut took: Vec<_> = (0..40)
      .map(|_| {
        std::thread::sleep(Duration::from_millis(37));
        open.press(at)
      })
      .collect();
    took.sort();
    println!(
      "{size:?} a press is seen in: median {:?}, 90% {:?}, worst {:?}",
      took[20], took[36], took[39]
    );
  }
}

#[cfg_attr(windows, test)]
pub fn a_frame_is_whole_and_stays_while_it_is_held() {
  // Each frame has one color, and no two in a row have near ones.
  let address = "data:text/html,<body style='margin:0;overflow:hidden'><script>n=0;f=()=>{document.body.style.background=\
                 'rgb('+(n*83%25256)+','+(n*131%25256)+','+(n*197%25256)+')';n++;requestAnimationFrame(f)};f()</script>";
  let size = (3840, 2160);
  let open = open_sized("whole", address, size);
  open.until_drawn();
  let points: Vec<_> = [1, 3, 5, 7, 9]
    .iter()
    .flat_map(|part| {
      [
        (size.0 * part / 10, size.1 * part / 10),
        (size.0 * part / 10, size.1 * (10 - part) / 10),
      ]
    })
    .collect();
  let (mut colors, mut before) = (0, None);
  let mut read = Duration::ZERO;
  let from = Instant::now();
  while from.elapsed() < Duration::from_secs(4) {
    let Some(frame) = open.shared.newest() else { continue };
    let reads = Instant::now();
    let first = open.shared.colors(&frame, &points);
    read = read.max(reads.elapsed());
    assert!(
      first.iter().all(|color| *color == first[0]),
      "a frame of two: {first:?}"
    );
    std::thread::sleep(Duration::from_millis(9));
    assert_eq!(
      open.shared.colors(&frame, &points),
      first,
      "drawn over while it was held"
    );
    colors += u32::from(before.replace(first[0]) != Some(first[0]));
  }
  println!(
    "{colors} frames looked at twice, each read in {read:?} at most; {:?}",
    open.page.frame_stats()
  );
  let is_slow = cfg!(target_os = "macos") && std::env::var_os("CI").is_some();
  assert!(colors > if is_slow { 5 } else { 100 });
}

#[cfg_attr(windows, test)]
pub fn the_last_frame_comes_after_every_texture_was_held() {
  let open = open("held", PAGE);
  open.shared.wait_for((320, 100), RED, Duration::from_secs(5));
  *open.shared.held.lock().unwrap() = usize::MAX;
  for shade in 1..=12 {
    open.eval(&format!("document.body.style.background='rgb(0,0,{})'", shade * 10));
    std::thread::sleep(Duration::from_millis(30));
  }
  let held = open.shared.shown.lock().unwrap().len();
  *open.shared.held.lock().unwrap() = 1;
  let newest = open.shared.shown.lock().unwrap().pop_back();
  open.shared.shown.lock().unwrap().clear();
  drop(newest);
  let took = open.shared.wait_for((320, 100), [0, 0, 120], Duration::from_secs(2));
  println!("{held} were held; the last came {took:?} after they were given back");
  // And a page that stands still has no more, but for a bar of a scroll that fades.
  std::thread::sleep(Duration::from_millis(300));
  let before = open.page.frame_stats().captured;
  std::thread::sleep(Duration::from_secs(1));
  assert!(open.page.frame_stats().captured < before + 5);
}

#[cfg(windows)]
#[test]
fn events_and_refusals_of_the_protocol_are_told() {
  let open = open("cdp", "about:blank");
  let (told, said) = mpsc::channel();
  open
    .page
    .on_cdp("Runtime.consoleAPICalled", move |event| drop(told.send(event)));
  open.page.cdp("Runtime.enable", json!({})).wait().unwrap();
  open.eval("console.log('hello')");
  let event = said.recv_timeout(Duration::from_secs(5)).unwrap();
  assert_eq!(event["args"][0]["value"], "hello");
  let refused = open.page.cdp("No.such", json!({})).wait().unwrap_err();
  assert!(
    matches!(&refused, lurq_browser_engine::Error::Refused(_)),
    "{refused:?}"
  );
  println!("refused with: {refused}");
}

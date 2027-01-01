//! What a page opens, drawn by lurq over a real page. Its window is past every monitor.
#![cfg(any(windows, target_os = "macos"))]
#![cfg_attr(target_os = "macos", allow(dead_code, reason = "run by `mac/main.rs`"))]

#[path = "../../lurq_browser_engine/tests/common/mod.rs"]
mod common;
mod stage;

use std::{
  sync::{Arc, Mutex},
  time::{Duration, Instant},
};

use common::{Folder, drawn_by_the_system, site_with};
use lurq::{
  app::{
    App, Tree,
    component::{Component, DevtoolsInspectable},
    ctx::Ctx,
    events::{ImeEvent, MouseButton},
  },
  components::{Column, Row, TextInput},
  core::{Locale, Signal},
  node::Element,
};
use lurq_browser::{Browser, EngineOptions, Life, Opens, PageOptions, Revive, Right, Rules, WebPage, WebView};
use serde_json::{Value, json};
use stage::Stage;

#[derive(Clone)]
struct Shown(WebPage, Signal<bool>, Signal<String>, Signal<bool>);

impl PartialEq for Shown {
  fn eq(&self, other: &Self) -> bool {
    self.0 == other.0
  }
}

impl DevtoolsInspectable for Shown {}

/// The page is 40 pixels below the window's top, under a field of the window's own.
struct Root;

impl Component for Root {
  type Props = Shown;

  fn create(_ctx: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let Shown(page, is_there, beside, says_stuck) = ctx.props::<Shown>().clone();
    let view = is_there
      .get()
      .then(|| WebView::new(&page).shows_stuck(says_stuck.get()));
    let field = TextInput::new(beside)
      .id("beside")
      .tab_index(0)
      .size(200.0, 30.0);
    Column::new()
      .child(Row::new().size(1280.0, 40.0).child(field))
      .child(Row::new().size(1280.0, 720.0).with_children(view))
  }
}

const PAGE: &str = "<!doctype html><body style='margin:0'><style>input,select{position:absolute;left:20px;width:200px;height:30px;\
  box-sizing:border-box}</style><select id=s style='top:20px'><option value=1>one<option value=2 disabled>two\
  <optgroup label=More><option value=3 selected>three<option value=4>four</optgroup></select>\
  <input id=day type=date value=2026-12-24 style='top:60px'><input id=week type=week value=2026-W52 style='top:100px'>\
  <input id=at type=time value=13:30 style='top:140px'><input id=color type=color value='#336699' style='top:180px'>\
  <input id=month type=month value=2026-12 style='top:220px'><input id=both type=datetime-local style='top:260px' \
  value=2026-12-24T13:30><script>said = []; moves = 0; addEventListener('mousemove', () => moves++); \
  addEventListener('change', e => said.push(e.target.id + '=' + e.target.value))</script>";

/// Its fields are let go of in this order: the folder once the browser no longer holds it.
struct Fixture {
  stage: Stage,
  page: WebPage,
  is_there: Signal<bool>,
  beside: Signal<String>,
  says_stuck: Signal<bool>,
  site: String,
  _browser: Browser,
  _folder: Folder,
}

fn open(name: &str, locale: &str, options: PageOptions) -> Fixture {
  static PAGES: [(&str, &str); 1] = [("/", PAGE)];
  let folder = Folder::new(name);
  let browser = Browser::start(EngineOptions {
    folder: folder.0.clone(),
    ..Default::default()
  })
  .unwrap();
  let site = site_with(&PAGES);
  let page = browser.open(&site, options);
  let (mut app, mut tree) = (App::new(), Tree::new());
  app.set_locale(Locale::for_tag(locale));
  let (is_there, beside) = (Signal::new(true), Signal::new(String::new()));
  let says_stuck = Signal::new(true);
  let shown = Shown(page.clone(), is_there.clone(), beside.clone(), says_stuck.clone());
  tree.mount_root::<Root>(&mut app, shown);
  let mut f = Fixture {
    stage: Stage::new(app, tree),
    page,
    is_there,
    beside,
    says_stuck,
    site,
    _browser: browser,
    _folder: folder,
  };
  // A page just begun takes a moment to be led the pointer.
  f.within(common::STARTS, "the page hears the pointer", |f| {
    f.stage.tree.mouse_move(600.0, 700.0);
    f.stage.tree.mouse_move(601.0, 700.0);
    // macOS takes a moment to say that a new window is seen, and until then the page has no scale of the screen.
    let is_laid = cfg!(windows) || f.page.frame_stats().captured > 0;
    is_laid && f.page.eval("window.moves > 0").wait() == Ok(json!(true))
  });
  f
}

impl Fixture {
  fn eval(&self, script: &str) -> Value {
    self.page.eval(script).wait().unwrap()
  }

  fn until(&mut self, what: &str, is: impl Fn(&mut Self) -> bool) {
    self.within(Duration::from_secs(10), what, is);
  }

  fn within(&mut self, limit: Duration, what: &str, is: impl Fn(&mut Self) -> bool) {
    let from = Instant::now();
    loop {
      self.stage.pass();
      if is(self) {
        return;
      }
      if from.elapsed() > limit {
        let got = self
          .page
          .eval("[String(window.got), window.at?.value, document.hasFocus(), document.activeElement?.id]")
          .wait_for(Duration::from_millis(300));
        let focused = self.focused();
        panic!(
          "not so in time: {what}; shown: {:?}; focused {focused:?}; got {got:?}",
          self.stage.texts()
        );
      }
      std::thread::sleep(Duration::from_millis(20));
    }
  }

  /// While a dialog is open the page says nothing.
  fn is(&self, script: &str, value: impl Into<Value>) -> bool {
    self.page.eval(script).wait_for(Duration::from_millis(300)) == Ok(value.into())
  }

  /// At a point of the page.
  fn press(&mut self, x: f32, y: f32) {
    self.stage.press(x, y + 40.0, MouseButton::Left);
  }

  /// In the window's own field.
  fn press_beside(&mut self) {
    self.stage.press(100.0, 15.0, MouseButton::Left);
    self.until("the field beside has the focus", |f| {
      f.focused().as_deref() == Some("beside")
    });
  }

  fn focused(&self) -> Option<String> {
    self.stage.tree.focused_element()?.id().map(str::to_owned)
  }

  fn shows(&mut self, text: &str) {
    self.until(text, |f| f.stage.says(text).is_some());
  }

  fn is_gone(&mut self, text: &str) {
    self.until(&format!("{text} is gone"), |f| f.stage.says(text).is_none());
  }

  #[cfg(target_os = "macos")]
  fn can_be_asked(&mut self) {
    common::has_a_camera();
    self.eval("window.was = 1");
    self.page.reload();
    self.until("the page knows of a camera", |f| {
      f.page.eval("!window.was && typeof navigator.mediaDevices").wait() == Ok(json!("object"))
    });
  }

  fn writes(&mut self, text: &str) {
    self.stage.tree.ime(ImeEvent::Commit(text.into()));
  }
}

#[cfg_attr(windows, test)]
pub fn a_list_is_lurqs() {
  let mut f = open("over-list", "en", PageOptions::default());
  f.press(60.0, 35.0);
  f.shows("four");
  f.shows("More");
  let (_, y) = f.stage.says("one").unwrap();
  assert!(y > 40.0 + 50.0, "the list is over its field: {y}");
  f.stage.press_what_says("four");
  f.until("four is chosen", |f| f.is("said.join()", "s=4"));
  f.is_gone("four");
  assert_eq!(drawn_by_the_system(), []);

  // By the keys, which go to the page again once it is closed.
  f.stage.key(" ");
  f.shows("one");
  f.until("the list has the keys", |f| {
    f.stage.key("Home");
    f.stage.key("Enter");
    f.eval("said.at(-1)") == "s=1"
  });
  f.is_gone("four");
  f.stage.key("F4");
  f.shows("four");
  f.stage.key("Escape");
  f.is_gone("four");
  f.press(60.0, 35.0);
  f.stage.press_what_says("one");
  f.is_gone("four");
  assert_eq!(
    f.eval("[said.length, s.value, document.activeElement.id]"),
    json!([2, "1", "s"])
  );
}

#[cfg_attr(windows, test)]
pub fn suggestions_are_lurqs_and_the_field_is_typed_in() {
  let mut f = open("over-suggestions", "en", PageOptions::default());
  f.eval(
    "document.body.insertAdjacentHTML('beforeend', '<input id=city list=cities style=top:300px><datalist id=cities>\
     <option>Kyiv<option value=Lviv label=West>L<option>Kharkiv</datalist>'); city.oninput = e => said.push(e.inputType); 0",
  );
  f.press(60.0, 315.0);
  f.shows("Kharkiv");
  f.shows("West");
  f.stage.key("k");
  f.until("only what fits is offered", |f| {
    f.is("city.value", "k") && f.stage.says("Lviv").is_none()
  });
  f.shows("Kyiv");
  f.stage.key("ArrowDown");
  f.stage.key("ArrowDown");
  f.stage.key("Enter");
  f.until("the second is taken", |f| f.is("city.value", "Kharkiv"));
  f.is_gone("Kharkiv");
  f.eval("said.length = 0; city.value = ''");
  f.press(60.0, 315.0);
  f.stage.press_what_says("Lviv");
  f.until("it is taken by a press", |f| {
    f.is("said.join()", "insertReplacementText,city=Lviv")
  });
  f.is_gone("Lviv");
  // The page has its field as it was once it is left.
  assert_eq!(f.eval("[document.activeElement.id, city.list]"), json!(["city", null]));
  assert_eq!(f.eval("city.blur(); city.getAttribute('list')"), "cities");
  assert_eq!(drawn_by_the_system(), []);
}

#[cfg_attr(windows, test)]
pub fn a_date_a_time_and_a_color_are_lurqs() {
  let mut f = open("over-pickers", "en", PageOptions::default());
  f.press(205.0, 75.0);
  f.shows("December 2026");
  f.stage.press_what_says("17");
  f.until("a day is chosen", |f| f.is("day.value", "2026-12-17"));
  f.is_gone("December 2026");
  f.press(205.0, 75.0);
  f.stage.press_what_says("Clear");
  f.until("it is empty", |f| f.is("day.value", ""));

  // They are fields of text on macOS.
  if cfg!(windows) {
    f.press(205.0, 115.0);
    f.stage.press_what_says("9");
    f.until("a week is chosen", |f| f.is("week.value", "2026-W50"));
    f.press(205.0, 235.0);
    f.stage.press_what_says("Mar");
    f.until("a month is chosen", |f| f.is("month.value", "2026-03"));
  }

  f.press(205.0, 155.0);
  f.stage.press_what_says("14");
  f.stage.press_what_says("Done");
  f.until("an hour is chosen", |f| f.is("at.value", "14:30"));
  f.press(205.0, 275.0);
  f.stage.press_what_says("31");
  f.stage.press_what_says("Done");
  f.until("a day and an hour are chosen", |f| {
    f.is("both.value", "2026-12-31T13:30")
  });

  f.press(100.0, 195.0);
  f.shows("#336699");
  f.stage.key("Escape");
  f.is_gone("#336699");
  assert_eq!(f.eval("color.value"), "#336699");
  assert_eq!(drawn_by_the_system(), []);
}

/// As the browser's own do.
#[cfg_attr(windows, test)]
pub fn a_press_on_its_field_closes_what_is_open() {
  let mut f = open("over-again", "en", PageOptions::default());
  // The arrow of the select; the little calendar, and what is written beside it; the color.
  for (at, shown) in [
    ((60.0, 35.0), "four"),
    ((205.0, 75.0), "December 2026"),
    ((205.0, 155.0), "Done"),
    ((100.0, 195.0), "#336699"),
  ] {
    for again in [at, (40.0, at.1)] {
      f.press(at.0, at.1);
      f.shows(shown);
      f.press(again.0, again.1);
      f.is_gone(shown);
      // Not opened again by the same press.
      for _ in 0..15 {
        f.stage.pass();
        std::thread::sleep(Duration::from_millis(20));
        assert!(f.stage.says(shown).is_none(), "{shown} is open again");
      }
    }
  }
  assert_eq!(f.eval("said.length"), 0);
  // The keys are the page's again.
  f.press(205.0, 75.0);
  f.shows("December 2026");
  f.press(205.0, 75.0);
  f.is_gone("December 2026");
  f.stage.key("F4");
  f.shows("December 2026");
}

#[cfg_attr(windows, test)]
pub fn a_dialog_is_lurqs_and_in_the_apps_language() {
  let mut f = open("over-dialogs", "uk", PageOptions::default());
  let ask = |f: &Fixture, script: &str| {
    f.eval(&format!(
      "window.got = 'nothing'; setTimeout(() => {{ got = {script} }}, 0)"
    ));
  };
  ask(&f, "confirm('Точно?')");
  f.shows("127.0.0.1 каже");
  f.shows("Точно?");
  assert!(f.stage.says("Більше не показувати діалоги цієї сторінки").is_none());
  f.stage.press_what_says("Гаразд");
  f.until("it is agreed to", |f| f.is("got", true));
  ask(&f, "confirm('Точно?')");
  f.stage.press_what_says("Скасувати");
  f.until("it is refused", |f| f.is("got", false));

  ask(&f, "prompt('Як вас звати?', 'Іван')");
  f.shows("Як вас звати?");
  f.until("the field has the focus", |f| f.stage.tree.ime_allowed());
  let (ctrl, meta) = (cfg!(windows), cfg!(target_os = "macos"));
  f.stage
    .tree
    .key_down_with_meta("a".into(), "KeyA".into(), false, ctrl, false, meta);
  f.writes("Марія");
  f.stage.key("Enter");
  f.until("it is answered", |f| f.is("got", "Марія"));

  // One dialog after another may be ended at once.
  ask(&f, "alert('раз')");
  f.stage.press_what_says("Більше не показувати діалоги цієї сторінки");
  f.stage.press_what_says("Гаразд");
  f.until("it is read", |f| f.is("got", Value::Null));
  ask(&f, "[alert('два'), confirm('три')]");
  f.until("no more are shown", |f| f.is("got", json!([null, false])));
}

#[cfg_attr(windows, test)]
pub fn a_page_that_waits_can_be_left() {
  let mut f = open("over-leaves", "en", PageOptions::default());
  f.eval("setTimeout(() => alert('stay here'), 0)");
  f.shows("stay here");
  let elsewhere = format!("{}elsewhere", f.site);
  f.page.go(&elsewhere);
  f.until("it is elsewhere", |f| {
    f.page.eval("location.pathname").wait() == Ok(json!("/elsewhere"))
  });
  f.is_gone("stay here");

  // Where nobody sees the page, nobody is waited for.
  f.eval("setTimeout(() => alert('anyone?'), 0)");
  f.shows("anyone?");
  f.is_there.set(false);
  f.until("it is passed over", |f| {
    f.page.eval("1").wait_for(Duration::from_millis(300)) == Ok(json!(1))
  });
  assert_eq!(f.eval("alert('anyone?'); 2"), 2);
}

#[cfg_attr(windows, test)]
pub fn a_site_signs_a_person_in() {
  let mut f = open("over-sign-in", "en", PageOptions::default());
  let secret = format!("{}secret", f.site);
  // The page has the keys, so what it asks takes them.
  f.press(600.0, 700.0);
  f.page.go(&secret);
  f.shows("Sign in to 127.0.0.1");
  f.until("the field has the focus", |f| f.stage.tree.ime_allowed());
  f.writes("person");
  f.stage.key("Tab");
  f.writes("word");
  f.stage.key("Enter");
  f.until("the page is there", |f| {
    f.page.eval("document.body.innerText").wait() == Ok(json!("ok"))
  });
  f.is_gone("Sign in to 127.0.0.1");
}

/// What a page asks for, as a person is told of it and as the rules have it.
#[cfg(windows)]
const WANTS: (&str, &str) = ("Show notifications", "notifications");
#[cfg(windows)]
const ASKS: &str = "Notification.requestPermission()";
#[cfg(target_os = "macos")]
const WANTS: (&str, &str) = ("Use the camera", "camera");
#[cfg(target_os = "macos")]
const ASKS: &str = common::RIGHT.1;

#[cfg_attr(windows, test)]
pub fn a_right_is_asked_for_and_remembered() {
  let rules = Rules::default();
  let kept = Arc::new(Mutex::new(String::new()));
  let into = Arc::clone(&kept);
  rules.on_change(move |rules| *into.lock().unwrap() = rules.to_json());
  let options = PageOptions {
    on_request: rules.requests(|_| Opens::Here),
    ..Default::default()
  };
  let mut f = open("over-rights", "en", options);
  #[cfg(target_os = "macos")]
  f.can_be_asked();
  let ask = |f: &Fixture| {
    f.eval(&format!("window.got = 'nothing'; ({ASKS}).then(said => got = said); 0"));
  };
  ask(&f);
  f.shows("127.0.0.1 asks for permission");
  f.shows(WANTS.0);
  f.stage.press_what_says("Remember my answer");
  f.stage.press_what_says("Block");
  f.until("it is refused", |f| f.is("got", "denied"));
  assert!(kept.lock().unwrap().contains(WANTS.1), "{}", kept.lock().unwrap());
  ask(&f);
  f.until("it is not asked again", |f| f.is("got", "denied"));
  assert!(f.stage.says("Block").is_none());

  if let Some(question) = rules.settle(
    &f.site,
    Right::Agent("click".into()),
    lurq_browser::Reply::new(|_: Option<()>| {}),
  ) {
    f.page.ask(question);
  }
  f.stage.press_what_says("Allow");
  f.is_gone("Allow");
}

#[cfg_attr(windows, test)]
pub fn a_page_that_crashed_says_so_and_is_loaded_again() {
  let options = PageOptions {
    revive: Revive::NEVER,
    ..Default::default()
  };
  let mut f = open("over-crashed", "en", options);
  f.press(60.0, 35.0);
  f.shows("four");
  #[cfg(windows)]
  let _ = f.page.cdp("Page.crash", json!({})).wait();
  #[cfg(target_os = "macos")]
  common::crash_at(&f.site);
  f.shows("This page crashed");
  assert!(f.stage.says("four").is_none(), "its list is still open");
  assert!(matches!(f.page.life().get_untracked(), Life::Crashed(_)));
  f.stage.press_what_says("Load again");
  f.is_gone("This page crashed");
  f.until("it is loaded anew", |f| {
    f.page.eval("said.length").wait() == Ok(json!(0))
  });
}

#[cfg_attr(windows, test)]
pub fn what_a_page_asks_leaves_the_keys_to_the_field_beside_it() {
  let mut f = open("over-beside", "en", PageOptions::default());
  f.press_beside();
  f.eval("window.got = 'nothing'; setTimeout(() => { got = prompt('Your name?') }, 100); 0");
  for _ in 0..30 {
    f.writes("d");
    f.stage.pass();
    std::thread::sleep(Duration::from_millis(20));
  }
  f.shows("Your name?");
  f.writes("e");
  f.stage.key("Enter");
  assert_eq!(f.beside.get_untracked(), format!("{}e", "d".repeat(30)));
  f.shows("Your name?");

  // It is a step of Tab away, and the page has the keys once it is answered.
  f.press_beside();
  f.stage.key("Tab");
  f.until("the dialog has the keys", |f| {
    f.stage.pass();
    f.stage.tree.ime_allowed() && f.focused().as_deref() != Some("beside")
  });
  f.writes("Maria");
  f.stage.key("Enter");
  f.until("it is answered", |f| f.is("got", "Maria"));
  f.is_gone("Your name?");
  f.until("the page has the focus", |f| f.is("document.hasFocus()", true));
}

#[cfg_attr(windows, test)]
pub fn a_list_nobody_pressed_leaves_the_keys_and_the_first_press() {
  let mut f = open("over-uncalled", "en", PageOptions::default());
  f.press_beside();
  // A list of WebKit's has no `showPicker()`, and a date has.
  let (opens, shown, says, chosen) = match cfg!(windows) {
    true => ("s.showPicker(); 0", "four", "four", "s.value == '4'"),
    false => ("day.showPicker(); 0", "December 2026", "17", "day.value == '2026-12-17'"),
  };
  f.eval(opens);
  f.shows(shown);
  f.writes("abc");
  assert_eq!(f.beside.get_untracked(), "abc");
  f.stage.press_what_says(says);
  f.until("it is chosen", |f| f.is(chosen, true));

  // One press beside a list, or a picker, that has the keys closes it and is the field's.
  for (at, shown) in [((60.0, 35.0), "one"), ((205.0, 75.0), "December 2026")] {
    f.beside.set(String::new());
    f.press(at.0, at.1);
    f.shows(shown);
    f.press_beside();
    f.is_gone(shown);
    f.writes("x");
    assert_eq!(f.beside.get_untracked(), "x");
  }
}

#[cfg(windows)]
#[test]
fn a_page_is_told_whether_it_has_the_focus() {
  let mut f = open("over-focus", "en", PageOptions::default());
  f.until("it came with none", |f| f.is("document.hasFocus()", false));
  for button in [MouseButton::Left, MouseButton::Middle] {
    f.stage.press(600.0, 700.0, button);
    f.until("a press gives it", |f| f.is("document.hasFocus()", true));
    f.press_beside();
    f.until("and one beside takes it", |f| f.is("document.hasFocus()", false));
  }
}

#[cfg(windows)]
#[test]
fn tab_goes_through_a_page_and_on() {
  let mut f = open("over-tab", "en", PageOptions::default());
  f.eval("document.body.innerHTML = '<button id=a>a</button><button id=b>b</button>'; 0");
  let is_at = |f: &mut Fixture, id: &str| {
    f.until(id, |f| f.is("document.hasFocus() && document.activeElement.id", id));
  };
  for _ in 0..2 {
    f.press_beside();
    f.stage.key("Tab");
    is_at(&mut f, "a");
    f.stage.key("Tab");
    is_at(&mut f, "b");
    f.stage.key("Tab");
    f.until("it goes on", |f| f.focused().as_deref() == Some("beside"));
    for down in [true, false] {
      let tree = &mut f.stage.tree;
      match down {
        true => tree.key_down("Tab".into(), "Tab".into(), true, false, false),
        false => tree.key_up("Tab".into(), "Tab".into(), true, false, false),
      };
    }
    is_at(&mut f, "b");
  }
}

#[cfg_attr(windows, test)]
pub fn the_zoom_is_the_apps_to_read_and_change() {
  let f = open("over-zoom", "en", PageOptions::default());
  let before = f.eval("devicePixelRatio").as_f64().unwrap();
  assert_eq!(f.page.zoom().get_untracked(), 1.0);
  f.page.set_zoom(1.5);
  assert!(common::within(5000, || f.eval("devicePixelRatio").as_f64() == Some(before * 1.5)));
  assert!(common::within(5000, || f.page.zoom().get_untracked() == 1.5));
}

#[cfg_attr(windows, test)]
pub fn that_a_page_does_not_answer_may_be_the_apps_to_say() {
  let mut f = open("over-stuck", "en", PageOptions::default());
  f.press_beside();
  f.page.life().set(Life::Stuck);
  let words = Locale::for_tag("en").web.stuck.to_string();
  f.shows(&words);
  assert_eq!(f.focused().as_deref(), Some("beside"));
  f.says_stuck.set(false);
  f.is_gone(&words);
  f.page.life().set(Life::Awake);
}

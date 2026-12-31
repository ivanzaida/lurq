//! What a person writes in a field for a password or a code, and what an agent is told of it. The window is past every
//! monitor.
#![cfg(any(windows, target_os = "macos"))]
#![cfg_attr(target_os = "macos", allow(dead_code, reason = "run by `mac/main.rs`"))]

#[path = "../../lurq_browser_engine/tests/common/mod.rs"]
mod common;
mod stage;

use std::{
  pin::pin,
  sync::Arc,
  task::{Context, Poll, Wake, Waker},
  thread::Thread,
  time::Duration,
};

use common::{Folder, site_with, within};
use lurq::{
  app::{
    App, Tree,
    component::{Component, DevtoolsInspectable},
    ctx::Ctx,
    events::{ImeEvent, MouseButton},
  },
  components::Row,
  node::Element,
};
use lurq_browser::{
  Browser, EngineOptions, JournalOptions, PageOptions, WebPage, WebView,
  agent::{AgentOptions, Answer, Desk, Tool},
};
use serde_json::{Value, json};
use stage::Stage;

const HIDDEN: &str = "•••";

static PAGES: [(&str, &str); 7] = [
  (
    "/",
    "<!doctype html><title>In</title><style>body{margin:0}input{display:block;width:200px;height:30px}</style>
    <input id=p type=password aria-label=Password><input id=c autocomplete='section-a one-time-code' aria-label=Code>
    <input id=t aria-label=Plain><p id=said>nothing</p>
    <div style=height:3000px></div><p id=end>the end</p>",
  ),
  (
    "/form",
    "<!doctype html><meta charset=utf-8><title>Form</title>
    <style>body{margin:0}input{display:block;width:200px;height:30px}</style>
    <form action=/found><input id=p name=p type=password aria-label=Password><input id=u name=u type=password></form>
    <script>p.oninput = () => console.log('so far ' + p.value)</script>",
  ),
  (
    "/found",
    "<!doctype html><title>Found</title><p id=said></p>
    <script>said.textContent = 'you wrote ' + new URLSearchParams(location.search).get('p')</script>",
  ),
  (
    "/shadow",
    "<!doctype html><title>Shadow</title><style>body{margin:0}</style><x-in></x-in><script>
    customElements.define('x-in', class extends HTMLElement {
      connectedCallback() {
        this.attachShadow({ mode: 'open' }).innerHTML =
          '<input type=password aria-label=Password style=display:block;width:200px;height:30px;box-sizing:border-box>';
        this.field = this.shadowRoot.firstChild;
        this.field.onfocus = () => { this.field.type = 'text' };
      }
    })</script>",
  ),
  (
    "/frame",
    "<!doctype html><title>Frame</title><style>body{margin:0}iframe{border:0;display:block}</style>
    <iframe id=f src=/ width=400 height=200></iframe><p id=said>nothing</p>",
  ),
  (
    "/boxes",
    "<!doctype html><title>Boxes</title><style>body{margin:0}input{width:30px;height:30px;padding:0;margin:0;border:0;
    float:left}</style><form><input id=a autocomplete=one-time-code maxlength=1><input id=b autocomplete=one-time-code
    maxlength=1><input id=c autocomplete=one-time-code maxlength=1><input id=d autocomplete=one-time-code maxlength=1>
    </form><br><p id=said>nothing</p><p id=split></p><p>1 of 4</p>
    <script>const all = [a, b, c, d];
    all.forEach((box, at) => box.oninput = () => {
      all[at + 1]?.focus();
      split.innerHTML = all.map(box => `<div>${box.value}</div>`).join('');
      said.textContent = 'code: ' + all.map(box => box.value).join('');
    })</script>",
  ),
  (
    "/tells",
    "<!doctype html><title>Tells</title><style>body{margin:0}input{display:block;width:200px;height:30px}</style>
    <input id=p type=password><script>p.oninput = () => parent.postMessage(p.value, '*')</script>",
  ),
];

struct Unparks(Thread);

impl Wake for Unparks {
  fn wake(self: Arc<Self>) {
    self.0.unpark();
  }
}

fn now<T>(work: impl Future<Output = T>) -> T {
  let waker = Waker::from(Arc::new(Unparks(std::thread::current())));
  let mut work = pin!(work);
  loop {
    match work.as_mut().poll(&mut Context::from_waker(&waker)) {
      Poll::Ready(done) => return done,
      Poll::Pending => std::thread::park(),
    }
  }
}

#[derive(Clone, PartialEq)]
struct Shown(WebPage);

impl DevtoolsInspectable for Shown {}

struct Root;

impl Component for Root {
  type Props = Shown;

  fn create(_ctx: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let Shown(page) = ctx.props::<Shown>().clone();
    Row::new().size(1280.0, 760.0).child(WebView::new(&page))
  }
}

/// A person and an agent at one page. The folder is let go of last.
struct Both {
  desk: Desk,
  page: WebPage,
  stage: Stage,
  site: String,
  _browser: Browser,
  _folder: Folder,
}

fn options() -> AgentOptions {
  AgentOptions {
    tools: Tool::ALL.to_vec(),
    rest: Duration::from_millis(1),
    ..Default::default()
  }
}

impl Both {
  fn at(name: &str, path: &str, options: AgentOptions) -> Self {
    Self::of(name, path, options, PageOptions::default())
  }

  fn of(name: &str, path: &str, options: AgentOptions, page: PageOptions) -> Self {
    let folder = Folder::new(name);
    let browser = Browser::start(EngineOptions {
      folder: folder.0.clone(),
      ..Default::default()
    })
    .unwrap();
    let site = site_with(&PAGES);
    let page = browser.open(
      &format!("{site}{path}"),
      PageOptions {
        journal: JournalOptions::all(),
        ..page
      },
    );
    let (mut app, mut tree) = (App::new(), Tree::new());
    tree.mount_root::<Root>(&mut app, Shown(page.clone()));
    let mut stage = Stage::new(app, tree);
    stage.until("the page is seen", |_| {
      (page.eval("[innerWidth, innerHeight]").wait() == Ok(json!([1280, 760]))).then_some(())
    });
    let desk = Desk::new(options);
    desk.put(&page);
    let both = Self {
      desk,
      page,
      stage,
      site,
      _browser: browser,
      _folder: folder,
    };
    assert_eq!(both.call("wait", json!({})).unwrap()["settled"], true);
    both
  }

  fn call(&self, tool: &str, args: Value) -> Result<Value, String> {
    match now(self.desk.call(&format!("page_{tool}"), args))? {
      Answer::Json(said) => Ok(said),
      _ => panic!("a picture"),
    }
  }

  fn read(&self) -> String {
    self.call("read", json!({})).unwrap()["text"]
      .as_str()
      .unwrap()
      .to_owned()
  }

  fn log(&self) -> String {
    self.call("log", json!({})).unwrap()["log"].as_str().unwrap().to_owned()
  }

  fn look(&self, whole: bool) -> Result<(), String> {
    now(self.desk.call("page_look", json!({ "whole": whole }))).map(|said| {
      assert!(matches!(said, Answer::Picture { .. }));
    })
  }

  fn eval(&self, script: &str) -> Value {
    self.page.eval(script).wait().unwrap()
  }

  /// `name` is an expression for the field, and `at` a point of it.
  fn person_goes_to(&mut self, name: &str, at: (f32, f32)) {
    let focused = format!(
      "(() => {{ const field = {name}; return field.ownerDocument.hasFocus() && field.getRootNode().activeElement === field }})()"
    );
    let page = self.page.clone();
    self.stage.until("the field is pressed", |stage| {
      stage.press(at.0, at.1, MouseButton::Left);
      (page.eval(&focused).wait() == Ok(json!(true))).then_some(())
    });
  }

  /// As a keyboard or an input method gives it: whole.
  fn person_writes(&mut self, name: &str, at: (f32, f32), text: &str) {
    self.person_goes_to(name, at);
    self.stage.tree.ime(ImeEvent::Commit(text.into()));
    let holds = format!("{name}.value.endsWith({})", json!(text));
    assert!(within(3000, || self.eval(&holds) == true), "{name} is not written in");
  }

  fn node(&self, name: &str) -> Value {
    let text = self.read();
    let is = |line: &&str| line.trim_start().starts_with('[') && line.contains(&format!("\"{name}\""));
    let line = text.lines().find(is).unwrap_or_else(|| panic!("{name}: {text}"));
    let number = line.split_once('[').unwrap().1.split_once(']').unwrap().0;
    json!(number.parse::<u64>().unwrap())
  }

  /// No tool that shows the page says it, nor whether a guess of it is right.
  #[track_caller]
  fn is_hidden(&self, secret: &str) {
    for (tool, args) in [("read", json!({})), ("log", json!({})), ("list", json!({}))] {
      let said = self.call(tool, args).unwrap().to_string();
      assert!(!said.contains(secret), "{tool}: {said}");
    }
    let wait = |args: Value| self.call("wait", args).unwrap()["is_so"].clone();
    assert_eq!(
      wait(json!({ "text": secret, "seconds": 0 })),
      false,
      "a guess is told right"
    );
    assert_eq!(
      wait(json!({ "gone": secret, "seconds": 0 })),
      true,
      "a guess is told right"
    );
    assert_eq!(
      wait(json!({ "address": secret, "seconds": 0 })),
      false,
      "a guess is told right"
    );
  }
}

const P: (f32, f32) = (100.0, 15.0);
const C: (f32, f32) = (100.0, 50.0);
const T: (f32, f32) = (100.0, 85.0);

#[cfg_attr(windows, test)]
pub fn what_a_person_writes_in_a_field_for_a_password_is_told_nowhere() {
  let mut both = Both::at("secret-told", "", options());
  both.person_writes("p", P, "hunter2");
  assert!(both.read().contains("textbox \"Password\""));
  both.is_hidden("hunter2");

  both.eval("p.type = 'text'; 1");
  both.is_hidden("hunter2");
  let read = both.read();
  assert!(read.contains(&format!("\"Password\" = \"{HIDDEN}\"")), "{read}");

  both.eval("said.textContent = 'it is hunter2, or HUNTER2'; document.title = 'hunter2'; console.log('hunter2'); 1");
  both.is_hidden("hunter2");
  both.is_hidden("HUNTER2");
  assert!(both.read().contains(&format!("it is {HIDDEN}, or {HIDDEN}")));
  assert_eq!(
    both.call("wait", json!({ "text": "it is", "seconds": 0 })).unwrap()["is_so"],
    true
  );
  // Each letter in an element of its own.
  both.eval("said.innerHTML = [...'hunter2'].map(letter => `<i>${letter}</i>`).join(''); 1");
  let read = both.read();
  assert!(!read.contains("\"h\"") && !read.contains("\"2\""), "{read}");

  // What an act answers, and what a dialog says.
  both.eval("history.replaceState(null, '', '/hunter2?a=hunter2#hunter2'); 1");
  both.is_hidden("hunter2");
  both.eval("setTimeout(() => alert('hunter2')); 1");
  let asked = || both.call("read", json!({})).unwrap();
  assert!(within(3000, || !asked()["waits_for"].is_null()));
  assert!(!asked().to_string().contains("hunter2"), "{}", asked());
  let answered = both.call("answer", json!({ "accept": true })).unwrap();
  assert!(!answered.to_string().contains("hunter2"), "{answered}");
  let none = both.call("read", json!({ "page": 9 })).unwrap_err();
  assert!(!none.contains("hunter2"), "{none}");
}

#[cfg_attr(windows, test)]
pub fn a_code_is_as_secret_as_a_password_and_one_of_two_is_too() {
  let mut both = Both::at("secret-code", "", options());
  both.person_writes("p", P, "correct horse");
  both.person_writes("c", C, "493 027");
  both.person_writes("t", T, "a plain word");
  both.eval("said.textContent = p.value + ' and ' + c.value + ' and ' + t.value; 1");
  both.is_hidden("493 027");
  both.is_hidden("correct horse");
  let read = both.read();
  assert!(
    read.contains(&format!("{HIDDEN} and {HIDDEN} and a plain word")),
    "{read}"
  );
  assert!(read.contains("\"Plain\" = \"a plain word\""), "{read}");
  // No more what it says of itself, and emptied and filled by the page.
  both.eval("c.removeAttribute('autocomplete'); c.value = '118 446'; said.textContent = c.value; 1");
  both.is_hidden("493 027");
  both.is_hidden("118 446");
}

#[cfg_attr(windows, test)]
pub fn a_field_in_a_shadow_tree_and_one_in_a_frame_are_secret() {
  let mut both = Both::at("secret-shadow", "shadow", options());
  // It is of the type `text` from the moment it has the focus.
  let field = "document.querySelector('x-in').field";
  both.person_writes(field, P, "hunter2");
  assert_eq!(both.eval(&format!("{field}.type")), "text");
  both.is_hidden("hunter2");
  assert!(both.look(false).is_err());

  both
    .call("go", json!({ "address": format!("{}frame", both.site) }))
    .unwrap();
  both.person_writes("f.contentDocument.getElementById('p')", P, "swordfish");
  both.eval("f.contentDocument.getElementById('p').type = 'text'; 1");
  both.is_hidden("swordfish");
  assert!(both.look(false).is_err());
  both.eval("said.textContent = f.contentDocument.getElementById('p').value; f.remove(); 1");
  both.is_hidden("swordfish");
}

#[cfg_attr(windows, test)]
pub fn no_picture_is_given_while_it_is_in_sight() {
  let mut both = Both::at("secret-look", "", options());
  both.look(false).unwrap();
  both.look(true).unwrap();
  both.person_writes("p", P, "hunter2");
  // Dots too: Edge has an eye in the field, and the page is not told of it.
  for whole in [false, true] {
    let why = both.look(whole).unwrap_err();
    assert!(why.contains("password") && !why.contains("hunter2"), "{why}");
  }
  both.eval("p.type = 'text'; 1");
  assert!(both.look(false).is_err());
  both.eval("scrollTo(0, 2000); 1");
  both.look(false).unwrap();
  assert!(both.look(true).is_err());
  both.eval("end.textContent = 'it was ' + p.value; end.scrollIntoView(); 1");
  assert!(both.look(false).is_err(), "it is written elsewhere, in sight");
  both.eval("end.textContent = ''; p.value = ''; scrollTo(0, 0); 1");
  both.look(false).unwrap();
  both.look(true).unwrap();
}

#[cfg_attr(windows, test)]
pub fn what_the_agent_wrote_itself_it_reads() {
  let mut both = Both::at("secret-own", "", options());
  for (name, text) in [("Password", "opensesame"), ("Code", "493027")] {
    let node = both.node(name);
    both.call("type", json!({ "node": node, "text": text })).unwrap();
  }
  both.eval("p.type = 'text'; said.textContent = p.value + ' ' + c.value; 1");
  let read = both.read();
  assert!(read.contains("\"Password\" = \"opensesame\""), "{read}");
  assert!(
    read.contains("\"Code\" = \"493027\"") && read.contains("opensesame 493027"),
    "{read}"
  );
  assert_eq!(
    both
      .call("wait", json!({ "text": "opensesame", "seconds": 0 }))
      .unwrap()["is_so"],
    true
  );
  both.look(false).unwrap();
  // A page that writes it in its own way.
  both.eval("c.value = '493-027'; 1");
  assert!(both.read().contains("\"Code\" = \"493-027\""));
  both.look(false).unwrap();
  // By keys, and what is left of it.
  let code = both.node("Code");
  both.call("type", json!({ "node": code, "text": "" })).unwrap();
  for key in ["7", "1", "9", "9", "3", "Backspace"] {
    both.call("key", json!({ "key": key })).unwrap();
  }
  assert_eq!(both.eval("c.value"), "7199");
  assert!(both.read().contains("\"Code\" = \"7199\""), "{}", both.read());
  both.look(false).unwrap();

  // The person's own after it is theirs, and so is what the agent adds to it.
  both.person_goes_to("p", P);
  both.eval("p.select(); 1");
  both.person_writes("p", P, "hunter2");
  both.eval("p.value = 'hunter2'; said.textContent = p.value; 1");
  both.is_hidden("hunter2");
  both.call("type", json!({ "text": "!!" })).unwrap();
  let whole = both.eval("said.textContent = p.value");
  assert!(whole.as_str().unwrap().contains("!!"), "{whole}");
  both.is_hidden("hunter2");
  assert!(both.look(false).is_err());
  // Until the agent has written another in its place.
  let password = both.node("Password");
  both
    .call("type", json!({ "node": password, "text": "mine again" }))
    .unwrap();
  both.eval("said.textContent = ''; 1");
  assert!(both.read().contains("\"Password\" = \"mine again\""), "{}", both.read());
  both.look(false).unwrap();
}

#[cfg_attr(windows, test)]
pub fn it_is_secret_in_the_next_document_and_at_another_site() {
  let mut both = Both::at("secret-next", "form", options());
  both.person_writes("p", P, "p@ss wörd&1");
  both.eval("p.form.requestSubmit(); 1");
  let found = || both.page.title().get_untracked() == "Found";
  assert!(within(10_000, found), "{}", both.page.address().get_untracked());
  both.call("wait", json!({})).unwrap();
  let address = both.page.address().get_untracked();
  assert!(address.contains("p%40ss+w%C3%B6rd%261"), "{address}");
  for part in ["p@ss wörd&1", "p%40ss", "%C3%B6rd"] {
    both.is_hidden(part);
  }
  let read = both.read();
  assert!(read.contains(&format!("you wrote {HIDDEN}")), "{read}");
  let theirs = both.site.replace("127.0.0.1", "localhost");
  // Encoded once more, as an address within an address is.
  let next =
    format!("location.href = '{theirs}found?p=' + encodeURIComponent('/in?p=' + encodeURIComponent('p@ss wörd&1')); 1");
  both.eval(&next);
  let there = || both.page.address().get_untracked().starts_with(&theirs);
  assert!(within(10_000, there));
  both.call("wait", json!({})).unwrap();
  assert!(both.page.address().get_untracked().contains("%2540ss"));
  for part in ["p@ss wörd&1", "p%40ss", "p%2540ss"] {
    both.is_hidden(part);
  }
}

#[cfg_attr(windows, test)]
pub fn a_page_that_tells_each_letter_does_not_tell_the_word() {
  let mut both = Both::at("secret-letters", "form", options());
  both.person_goes_to("p", P);
  for letter in "hunter2x".chars() {
    both.stage.tree.ime(ImeEvent::Commit(letter.to_string()));
  }
  assert!(within(3000, || both.eval("p.value") == "hunter2x"));
  let log = both.log();
  assert!(log.contains("so far h"), "{log}");
  assert!(!log.contains("hunt"), "{log}");
  // What it was on its way is left out where the page shows it, and a word that begins the same is not.
  both.eval("document.body.append('now hunter. a hunting hat'); 1");
  let read = both.read();
  assert!(read.contains(&format!("now {HIDDEN}. a hunting hat")), "{read}");
}

#[cfg_attr(windows, test)]
pub fn a_short_value_is_hidden_in_its_field_and_takes_nothing_from_the_page() {
  let mut both = Both::at("secret-short", "", options());
  both.person_writes("p", P, "e");
  both.eval("p.type = 'text'; said.textContent = 'here, there'; 1");
  let read = both.read();
  assert!(read.contains(&format!("\"Password\" = \"{HIDDEN}\"")), "{read}");
  assert!(read.contains("here, there") && read.contains("the end"), "{read}");
  assert!(both.look(false).is_err());
}

#[cfg_attr(windows, test)]
pub fn a_code_in_boxes_is_one_secret() {
  let mut both = Both::at("secret-boxes", "boxes", options());
  for (name, x, digit) in [("a", 15.0, "4"), ("b", 45.0, "9"), ("c", 75.0, "1"), ("d", 105.0, "7")] {
    both.person_writes(name, (x, 15.0), digit);
  }
  assert_eq!(both.eval("said.textContent"), "code: 4917");
  both.is_hidden("4917");
  let read = both.read();
  assert!(read.contains("1 of 4"), "{read}");
  for digit in ["\"4\"", "\"9\"", "\"7\""] {
    assert!(!read.contains(digit), "{read}");
  }
  assert!(both.look(false).is_err());
}

#[cfg_attr(windows, test)]
pub fn a_field_in_a_frame_of_another_site_is_secret() {
  let mut both = Both::at("secret-other", "", options());
  let theirs = both.site.replace("127.0.0.1", "localhost");
  both.eval(&format!(
    "onmessage = event => {{ said.textContent = event.data }}; p.remove(); c.remove();
    document.body.prepend(Object.assign(document.createElement('iframe'),
      {{ src: '{theirs}tells', style: 'border:0;display:block;width:400px;height:100px' }})); 1"
  ));
  both.call("wait", json!({})).unwrap();
  both.look(false).unwrap();
  let page = both.page.clone();
  // Its process is led the pointer a moment after it is there.
  both.stage.until("it is written in", |stage| {
    stage.press(P.0, P.1, MouseButton::Left);
    stage.tree.ime(ImeEvent::Commit("hunter2".into()));
    std::thread::sleep(Duration::from_millis(100));
    let said = page.eval("said.textContent").wait().unwrap();
    said.as_str().unwrap().starts_with("hunter2").then_some(())
  });
  both.is_hidden("hunter2");
  both.eval("said.textContent = ''; 1");
  assert!(both.look(false).is_err());
}

#[cfg_attr(windows, test)]
pub fn it_is_secret_where_a_page_runs_no_scripts_and_has_the_systems_pickers() {
  let bare = PageOptions {
    runs_scripts: false,
    system_pickers: true,
    ..Default::default()
  };
  let mut both = Both::of("secret-bare", "", options(), bare);
  both.person_writes("c", C, "493027");
  both.is_hidden("493027");
  assert!(both.look(false).is_err());
  both.eval("history.replaceState(null, '', '/493027'); 1");
  both.is_hidden("493027");
}

#[cfg_attr(windows, test)]
pub fn a_document_written_anew_has_secrets_too() {
  let mut both = Both::at("secret-anew", "", options());
  both.eval(
    "document.open(); document.write('<style>body{margin:0}input{display:block;width:200px;height:30px}</style>' +
      '<input id=p type=password><p id=said>nothing</p>'); document.close();
    p.oninput = () => { said.textContent = p.value; p.remove() }; 1",
  );
  both.person_goes_to("p", P);
  both.stage.tree.ime(ImeEvent::Commit("hunter2".into()));
  assert!(within(3000, || both.eval("said.textContent") == "hunter2"));
  both.is_hidden("hunter2");
  assert!(both.look(false).is_err());
}

#[cfg_attr(windows, test)]
pub fn an_app_may_hide_nothing() {
  let open = AgentOptions {
    hides_secrets: false,
    ..options()
  };
  let mut both = Both::at("secret-off", "", open);
  both.person_writes("c", C, "493027");
  assert!(both.read().contains("\"Code\" = \"493027\""));
  both.look(false).unwrap();
}

#[cfg_attr(windows, test)]
pub fn a_value_the_page_brought_is_secret_too() {
  let both = Both::at("secret-brought", "", options());
  both.eval("p.value = 'kept by the site'; said.textContent = p.value; p.type = 'text'; 1");
  both.is_hidden("kept by the site");
  assert!(both.look(false).is_err());
  // Known though the page left before anyone asked.
  both.eval("c.value = '662 048'; location.href = '/found?p=' + c.value; 1");
  assert!(within(10_000, || both.page.title().get_untracked() == "Found"));
  both.is_hidden("662 048");
}

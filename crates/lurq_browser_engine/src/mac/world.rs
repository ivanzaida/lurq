//! Scripts: the page's own, and ours in a world apart, which the page's do not see.

use std::cell::Cell;

use block2::RcBlock;
use objc2::{
  rc::{Retained, Weak},
  runtime::AnyObject,
};
use objc2_foundation::{
  NSArray, NSError, NSJSONSerialization, NSJSONWritingOptions, NSNumber, NSString, NSUUID, ns_string,
};
use objc2_web_kit::{WKContentWorld, WKErrorCode, WKFrameInfo, WKMediaPlaybackState, WKWebView};
use serde_json::{Value, json};

use super::{mtm, plan::Making};
use crate::{CdpResult, Error, fields, secrets};

const OWN: &str = include_str!("../js/own.js");
const PAGE: &str = include_str!("../js/page.js");

/// What an expression gives, as a text: its value, what was thrown, or nothing for a promise, which is left by a name.
/// WebKit gives the answer of a call that may wait only once what the script set off at once is over.
fn run(expression: &str, left: &str) -> String {
  format!(
    "(() => {{ try {{
const given = {expression};
if (typeof given?.then !== 'function') return JSON.stringify({{ given }});
Object.defineProperty(globalThis, {left}, {{ value: given, configurable: true }});
return null;
}} catch (error) {{ return JSON.stringify({{ thrown: `${{error}}` }}) }} }})()",
    left = json!(left),
  )
}

/// Whether the page lets a text be run.
const MAY: &str = "(() => { try { (0, eval)('0'); return true } catch { return false } })()";

pub(super) fn own() -> Retained<WKContentWorld> {
  // SAFETY: a world of a name is one for the whole program.
  unsafe { WKContentWorld::worldWithName(ns_string!("lurq"), mtm()) }
}

pub(super) fn pages() -> Retained<WKContentWorld> {
  // SAFETY: called on the main thread.
  unsafe { WKContentWorld::pageWorld(mtm()) }
}

/// What a page's documents are given before their own scripts: for our world, and for the page's.
pub(super) fn scripts(of: &Making) -> (Vec<String>, Vec<String>) {
  let options = &of.options;
  let [red, green, blue] = options.background;
  let journal = &options.journal;
  let wants = json!({
    "console": journal.console,
    "errors": journal.errors,
    "network": journal.network,
    "muted": options.muted,
    "background": (options.background != [255; 3]).then(|| format!("rgb({red} {green} {blue})")),
  });
  let given = |script: &str| format!("((TOKEN, WANTS) => {{\n{script}\n}})({}, {wants})", json!(of.secret));
  let (mut own, mut pages) = (vec![given(OWN), secrets::WATCHES.into()], vec![given(PAGE)]);
  if !options.system_pickers {
    own.push(fields::TAKES.into());
    pages.push(fields::SHOWS.into());
  }
  pages.extend(options.start_scripts.iter().cloned());
  (own, pages)
}

fn error(said: &NSError) -> Error {
  let why = || {
    let thrown = said.userInfo().objectForKey(ns_string!("WKJavaScriptExceptionMessage"));
    let thrown = thrown.and_then(|thrown| thrown.downcast::<NSString>().ok());
    thrown.unwrap_or_else(|| said.localizedDescription()).to_string()
  };
  match WKErrorCode(said.code()) {
    WKErrorCode::WebContentProcessTerminated => Error::Crashed,
    WKErrorCode::WebViewInvalidated => Error::Gone,
    WKErrorCode::JavaScriptResultTypeIsUnsupported => Error::Wrong(why()),
    _ => Error::Refused(why()),
  }
}

type Given = Result<Option<Retained<AnyObject>>, Error>;

/// A block may be called again, and an answer comes once.
pub(super) fn once<T>(answered: impl FnOnce(T) + 'static) -> impl Fn(T) + 'static {
  let answered = Cell::new(Some(answered));
  move |given| {
    if let Some(answered) = answered.take() {
      answered(given);
    }
  }
}

/// What a script of ours gives is always of a kind WebKit knows: another is what it makes of a process that ended.
fn is_whole(given: Given) -> Given {
  match given {
    Err(Error::Wrong(_)) => Err(Error::Crashed),
    given => given,
  }
}

fn told(answered: impl FnOnce(Given) + 'static) -> RcBlock<dyn Fn(*mut AnyObject, *mut NSError)> {
  let answered = once(answered);
  RcBlock::new(move |given: *mut AnyObject, why: *mut NSError| {
    // SAFETY: WebKit gives one of the two, or none.
    let (given, why) = unsafe { (Retained::retain(given), Retained::retain(why)) };
    answered(match why {
      Some(why) => Err(error(&why)),
      None => Ok(given),
    });
  })
}

/// Runs the body of a function that may wait, and gives what it returns.
fn call(
  view: &WKWebView,
  world: &WKContentWorld,
  frame: Option<&WKFrameInfo>,
  body: &str,
  answered: impl FnOnce(Given) + 'static,
) {
  // SAFETY: called on the main thread.
  unsafe {
    view.callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
      &NSString::from_str(body),
      None,
      frame,
      world,
      Some(&told(move |given| answered(is_whole(given)))),
    );
  }
}

fn read(given: Option<Retained<AnyObject>>) -> Option<Value> {
  let text = given?.downcast::<NSString>().ok()?.to_string();
  serde_json::from_str(&text).ok()
}

/// What an expression gives in our world.
pub(super) fn ask(
  view: &WKWebView,
  frame: Option<&WKFrameInfo>,
  asked: &str,
  answered: impl FnOnce(CdpResult) + 'static,
) {
  let body = format!("return JSON.stringify(await ({asked}))");
  call(view, &own(), frame, &body, move |given| {
    answered(given.map(|given| read(given).unwrap_or_default()));
  });
}

/// Tells once the page answers, with no script asked: while one is owed an answer, the process goes before others, that
/// of a page which hangs too, whose view is long gone.
pub(super) fn once_answers(view: &WKWebView, told: impl FnOnce() + 'static) {
  let told = once(move |_: WKMediaPlaybackState| told());
  // SAFETY: the block takes what WebKit gives.
  unsafe { view.requestMediaPlaybackStateWithCompletionHandler(&RcBlock::new(told)) };
}

type Answered = Box<dyn FnOnce(CdpResult)>;

/// A script of the page's world, with the name by which it leaves a promise.
struct Script {
  /// Held, it would never end where the script does not.
  view: Weak<WKWebView>,
  text: String,
  left: String,
  answered: Answered,
}

/// The value of the last expression of a script of the page's world, a promise's once it is kept.
pub(super) fn evaluate(view: &Retained<WKWebView>, text: &str, answered: impl FnOnce(CdpResult) + 'static) {
  let script = Script {
    view: Weak::from_retained(view),
    text: text.to_owned(),
    left: format!("lurq{}", NSUUID::new().UUIDString()),
    answered: Box::new(answered),
  };
  script.look();
}

impl Script {
  fn view(&self) -> Option<Retained<WKWebView>> {
    self.view.load()
  }

  fn look(self) {
    let Some(view) = self.view() else {
      return (self.answered)(Err(Error::Gone));
    };
    let whole = run(&format!("(0, eval)({})", json!(self.text)), &self.left);
    run_now(
      &view,
      &format!("{MAY} ? {whole} : false"),
      move |given| match is_whole(given) {
        Ok(Some(given)) if given.downcast_ref::<NSNumber>().is_some() => self.tries_expression(),
        given => self.takes(given),
      },
    );
  }

  /// The page forbids to run a text.
  fn tries_expression(self) {
    let Some(view) = self.view() else {
      return (self.answered)(Err(Error::Gone));
    };
    let whole = run(&format!("(\n{}\n)", self.text), &self.left);
    run_now(&view, &whole, move |given| match is_whole(given) {
      // It is more than that, and none of it ran.
      Err(Error::Refused(why)) if why.starts_with("SyntaxError") => self.tries_as_given(),
      given => self.takes(given),
    });
  }

  fn takes(self, given: Given) {
    let said = match given.map(read) {
      Ok(Some(said)) => said,
      Ok(None) => return self.wait(),
      Err(why) => return (self.answered)(Err(why)),
    };
    (self.answered)(match said["thrown"].as_str() {
      Some(why) => Err(Error::Refused(why.to_owned())),
      None => Ok(said["given"].clone()),
    });
  }

  fn wait(self) {
    let Some(view) = self.view() else {
      return (self.answered)(Err(Error::Gone));
    };
    let left = json!(self.left);
    // Let go of by the page, a promise nobody else holds is collected, and never answers.
    let body = format!(
      "try {{ return JSON.stringify({{ given: await globalThis[{left}] }}) }} finally {{ delete globalThis[{left}] }}"
    );
    call(&view, &pages(), None, &body, move |given| {
      (self.answered)(given.and_then(|given| match read(given) {
        Some(mut said) => Ok(said["given"].take()),
        None => Err(Error::Refused("the page went elsewhere before it answered".into())),
      }));
    });
  }

  /// It gives a plain value, and no promise is waited for.
  fn tries_as_given(self) {
    let Some(view) = self.view() else {
      return (self.answered)(Err(Error::Gone));
    };
    run_now(&view, &self.text, move |given| {
      (self.answered)(given.map(|given| {
        let Some(given) = given else { return Value::Null };
        let list = NSArray::from_retained_slice(&[given]);
        // SAFETY: asked first whether it can be written.
        let written = unsafe {
          NSJSONSerialization::isValidJSONObject(&list)
            .then(|| NSJSONSerialization::dataWithJSONObject_options_error(&list, NSJSONWritingOptions::empty()).ok())
        };
        let written = written.flatten().map(|written| written.to_vec()).unwrap_or_default();
        serde_json::from_slice::<Value>(&written).unwrap_or_default()[0].take()
      }));
    });
  }
}

/// Runs a script as it is, and gives what its last expression does.
fn run_now(view: &WKWebView, script: &str, answered: impl FnOnce(Given) + 'static) {
  // SAFETY: the block takes what WebKit gives.
  unsafe {
    view.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
      &NSString::from_str(script),
      None,
      &pages(),
      Some(&told(answered)),
    );
  }
}

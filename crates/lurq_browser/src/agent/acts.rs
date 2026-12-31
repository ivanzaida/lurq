//! What an agent does in a page.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{
  Tool,
  reads::{eval, in_time, node_of},
  sys::{self, run_on},
};
use crate::{AtWork, Life, WebPage, tell};

const LOOKS: Duration = Duration::from_millis(200);

/// What is written in a field that takes no typing, and what a list chooses. The page hears of both as of a person's.
const SET: &str = "function (value) {
  const heard = ['input', 'change'];
  if (this instanceof HTMLSelectElement) {
    const is = option => option.value === value || option.label.trim() === value.trim();
    const at = [...this.options].findIndex(option => !option.disabled && is(option));
    if (at < 0) return [...this.options].filter(option => !option.disabled).map(option => option.label.trim());
    this.selectedIndex = at;
  } else {
    this.value = value;
    if (this.value !== value) return this.type;
  }
  for (const kind of heard) this.dispatchEvent(new Event(kind, { bubbles: true, composed: kind === 'input' }));
  return true;
}";
/// Whether a field is written by its value alone.
const IS_PICKED: &str = "function () {
  return this instanceof HTMLInputElement &&
    ['date', 'month', 'week', 'time', 'datetime-local', 'color', 'range'].includes(this.type);
}";

pub(super) async fn does(tool: Tool, page: &WebPage, args: &Value) -> Result<Value, String> {
  let text = |name: &str| args[name].as_str().ok_or_else(|| format!("`{name}` is needed"));
  match tool {
    Tool::Go => go(page, text("address")?).await?,
    Tool::Click => {
      let at = match (args["x"].as_f64(), args["y"].as_f64()) {
        (Some(x), Some(y)) => (x, y),
        _ => sys::middle(page, node_of(args)?).await?,
      };
      sys::press(page, at, args["double"] == true).await?;
    }
    Tool::Type => {
      match args["node"].as_u64() {
        Some(node) => write(page, node, text("text")?).await?,
        None => sys::insert(page, text("text")?).await?,
      }
      if args["enter"] == true {
        key(page, "Enter").await?;
      }
    }
    Tool::Key => key(page, text("key")?).await?,
    Tool::Scroll => scroll(page, args).await?,
    Tool::Choose => choose(page, node_of(args)?, text("option")?).await?,
    Tool::Script => return eval(page, text("script")?).await,
    Tool::Answer => answer(page, args)?,
    Tool::Cdp => {
      let params = args.get("params").cloned().unwrap_or_else(|| json!({}));
      return in_time(page, page.cdp(text("method")?, params)).await;
    }
    _ => return Err("not an act".into()),
  }
  Ok(Value::Null)
}

async fn go(page: &WebPage, address: &str) -> Result<(), String> {
  match address {
    "back" => page.back(),
    "forward" => page.forward(),
    // The app's own `reload` sends a form again, and an agent would order twice.
    "reload" => {
      page.0.over.clear();
      page.0.page.reload_unsent();
    }
    address => {
      // One that hangs or fell answers nothing, and one with a dialog open may open the next.
      let is_held = page.stands_still().await == Ok(true);
      if is_held || page.life().get_untracked() != Life::Awake {
        if is_held {
          page.0.over.be_quiet();
        }
        page.go(address);
        return Ok(());
      }
      page.0.over.clear();
      let went = sys::load(page, address).await;
      went.map_err(|error| format!("{address} did not load: {error}"))?;
    }
  }
  Ok(())
}

async fn write(page: &WebPage, node: u64, text: &str) -> Result<(), String> {
  if run_on(page, node, IS_PICKED, json!([])).await? == true {
    return match run_on(page, node, SET, json!([text])).await? {
      Value::Bool(true) => Ok(()),
      kind => Err(format!("a field of the type {kind} does not take {text:?}")),
    };
  }
  sys::select_all(page, node).await?;
  match text {
    "" => key(page, "Backspace").await,
    text => sys::insert(page, text).await,
  }
}

async fn choose(page: &WebPage, node: u64, option: &str) -> Result<(), String> {
  match run_on(page, node, SET, json!([option])).await? {
    Value::Bool(true) => Ok(()),
    Value::Array(options) => Err(format!("it has no such option, but {}", json!(options))),
    _ => Err("it is no list to choose from".into()),
  }
}

/// `ctrl+shift+a`, `Enter`.
async fn key(page: &WebPage, keys: &str) -> Result<(), String> {
  // A plus is a key too.
  let (held, key) = match keys.strip_suffix("++") {
    Some(held) => (held, "+"),
    None => keys
      .rsplit_once('+')
      .filter(|(_, key)| !key.is_empty())
      .unwrap_or(("", keys)),
  };
  let mut modifiers = crate::Modifiers::default();
  for name in held.split('+').filter(|name| !name.is_empty()) {
    match name.to_ascii_lowercase().as_str() {
      "ctrl" | "control" => modifiers.ctrl = true,
      "shift" => modifiers.shift = true,
      "alt" => modifiers.alt = true,
      "meta" | "cmd" => modifiers.meta = true,
      _ => return Err(format!("{name} is no key to hold")),
    }
  }
  let key = if key == "Space" { " " } else { key };
  let code = match key.chars().next().filter(|_| key.chars().count() == 1) {
    Some(' ') => "Space".to_owned(),
    Some(letter) if letter.is_ascii_alphabetic() => format!("Key{}", letter.to_ascii_uppercase()),
    Some(digit) if digit.is_ascii_digit() => format!("Digit{digit}"),
    _ => key.to_owned(),
  };
  page.press_key(key, &code, modifiers);
  sys::took(page).await
}

async fn scroll(page: &WebPage, args: &Value) -> Result<(), String> {
  let by = |name: &str| args[name].as_f64().unwrap_or_default();
  let (right, down) = (by("right"), by("down"));
  let at = match args["node"].as_u64() {
    Some(node) => sys::middle(page, node).await?,
    None => sys::middle_of_view(page).await?,
  };
  if (right, down) == (0.0, 0.0) {
    return match args["node"].is_null() {
      true => Err("say how far, or to which node".into()),
      false => Ok(()),
    };
  }
  sys::wheel(page, at, (right, down)).await
}

/// The dialogs of a page's scripts are the agent's to answer; what a site wants to be allowed is the person's.
fn answer(page: &WebPage, args: &Value) -> Result<(), String> {
  let accept = args["accept"].as_bool().ok_or("`accept` is needed")?;
  match page.0.over.answer_dialog(accept, args["text"].as_str()) {
    true => Ok(()),
    false => Err("no dialog is open that is yours to answer".into()),
  }
}

/// Clients end a call that takes a minute, so it is called again to go on waiting.
pub(super) async fn ask_person(page: &WebPage, args: &Value) -> Result<Value, String> {
  let text = args["text"]
    .as_str()
    .filter(|text| !text.trim().is_empty())
    .ok_or("`text` is needed")?;
  let limit = Duration::from_secs(args["seconds"].as_u64().unwrap_or(45).min(600));
  let asks = AtWork::Asks(text.to_owned());
  tell(page.at_work(), asks.clone());
  let from = Instant::now();
  while page.at_work().with_untracked(|at| *at == asks) {
    if from.elapsed() >= limit {
      if page.0.sink.is_in_a_view() {
        return Ok(json!({ "done": false, "next": "call it again to go on waiting" }));
      }
      page.0.hands.turn(asks, AtWork::NoAgent);
      return Err("nobody sees this page now".into());
    }
    page.after(LOOKS).await.map_err(|error| error.to_string())?;
  }
  // They took the page over, and are at it.
  while page.at_work().with_untracked(|at| *at == AtWork::Person) && from.elapsed() < limit {
    page.after(LOOKS).await.map_err(|error| error.to_string())?;
  }
  let done = page.at_work().with_untracked(|at| *at != AtWork::Person);
  Ok(json!({ "done": done, "address": page.address().get_untracked(), "title": page.title().get_untracked() }))
}

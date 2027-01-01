//! What an agent reads of a page.

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Answer, Failure, Why, desk::first, outline::outline, secrecy::Secrecy, sys};
use crate::{At, End, Entry, Pending, Settle, Settled, WebPage, What};

const ANSWERS: Duration = Duration::from_secs(20);

pub(super) async fn eval(page: &WebPage, script: &str) -> Result<Value, Failure> {
  in_time(page, page.eval(script)).await
}

/// A page that a script holds answers nothing.
pub(super) async fn in_time<T>(page: &WebPage, asked: Pending<T>) -> Result<T, Failure> {
  match first(asked, page.after(ANSWERS)).await {
    Some(said) => said.map_err(Failure::from),
    None => Err(Failure::new(
      Why::NoAnswer,
      "the page does not answer: a script holds it. Load it again, or go elsewhere",
    )),
  }
}

pub(super) fn node_of(args: &Value) -> Result<u64, Failure> {
  args["node"]
    .as_u64()
    .ok_or_else(|| "`node` is the number the read tool gives in brackets".into())
}

/// The characters from `from` on, at the end of a line where one is near.
fn cut(text: &str, longest: usize) -> Vec<&str> {
  let (mut parts, mut rest) = (Vec::new(), text);
  while let Some((end, _)) = rest.char_indices().nth(longest) {
    let end = rest[..end].rfind('\n').map_or(end, |line| line + 1);
    let (part, after) = rest.split_at(end);
    parts.push(part);
    rest = after;
  }
  parts.push(rest);
  parts
}

pub(super) async fn read(page: &WebPage, args: &Value, longest: usize, secrecy: &Secrecy) -> Result<Value, Failure> {
  let (mut tree, mut frames) = sys::trees(page).await?;
  let trees = std::iter::once(&mut tree).chain(frames.values_mut());
  secrecy.hide_in(page, trees).await?;
  let text = outline(&tree, &frames);
  let parts = cut(&text, longest.max(1000));
  let part = args["part"].as_u64().unwrap_or(1).max(1) as usize;
  let shown = parts
    .get(part - 1)
    .ok_or_else(|| format!("the page has {} parts", parts.len()))?;
  let mut said = json!({
    "address": page.address().get_untracked(),
    "title": page.title().get_untracked(),
    "text": shown,
  });
  if parts.len() > 1 {
    (said["part"], said["of"]) = (json!(part), json!(parts.len()));
  }
  if let Some(dialog) = page.0.over.dialog() {
    said["waits_for"] = dialog;
  }
  Ok(said)
}

/// As a person sees it, in CSS pixels, so that no picture is larger than the page.
pub(super) async fn look(page: &WebPage, args: &Value, secrecy: &Secrecy) -> Result<Answer, Failure> {
  let is_whole = args["whole"] == true;
  secrecy.is_out_of_sight(page, is_whole).await?;
  let data = sys::picture(page, is_whole.then_some(TALLEST)).await?;
  // It may have come into sight meanwhile.
  secrecy.is_out_of_sight(page, is_whole).await?;
  Ok(Answer::Picture {
    data,
    mime: "image/jpeg",
  })
}

/// Of a picture of a whole page.
const TALLEST: f64 = 8000.0;

pub(super) async fn wait(page: &WebPage, args: &Value, settle: Settle, secrecy: &Secrecy) -> Result<Value, Failure> {
  let limit = Duration::from_secs(args["seconds"].as_u64().unwrap_or(10).min(50));
  let part = |name: &str| args[name].as_str();
  let (text, gone, address) = (part("text"), part("gone"), part("address"));
  let from = Instant::now();
  if (text, gone, address) == (None, None, None) {
    let settled = page.watch().settled(Settle { limit, ..settle }).await;
    return Ok(json!({ "settled": settled? == Settled::Quiet, "waits_for": page.0.over.dialog() }));
  }
  loop {
    // Whether what the page says was cleaned of all that its fields hold.
    let mut is_known = true;
    let body = match (text, gone) {
      (None, None) => String::new(),
      // A page between two documents has no body.
      _ => match eval(page, "document.body?.innerText ?? ''").await? {
        Value::String(body) => {
          is_known = secrecy.learn(page).await.is_ok();
          secrecy.clean(body)
        }
        _ => String::new(),
      },
    };
    let is_so = is_known
      && text.is_none_or(|text| body.contains(text))
      && gone.is_none_or(|gone| !body.contains(gone))
      && address.is_none_or(|part| secrecy.clean(page.address().get_untracked()).contains(part));
    if is_so || from.elapsed() >= limit {
      return Ok(json!({ "is_so": is_so, "after_ms": from.elapsed().as_millis() as u64 }));
    }
    page.after(Duration::from_millis(150)).await?;
  }
}

/// The query may hold a token, and is not the log's to give.
fn bare(address: &str) -> &str {
  address.split(['?', '#']).next().unwrap_or(address)
}

fn line(entry: &Entry) -> String {
  let at = |at: &Option<At>| {
    let at = at.as_ref();
    at.map_or_else(String::new, |at| {
      format!(" ({}:{}:{})", bare(&at.address), at.line, at.column)
    })
  };
  let said = match &entry.what {
    What::Went(address) => format!("went to {}", bare(address)),
    What::Console { level, text, at: place } => format!("console {level:?}: {text}{}", at(place)),
    What::Error { text, at: place } => format!("uncaught {text}{}", at(place)),
    What::Notice { level, text, address } => {
      let of = address
        .as_deref()
        .map_or_else(String::new, |address| format!(" ({})", bare(address)));
      format!("browser {level:?}: {text}{of}")
    }
    What::Request {
      method,
      address,
      took,
      end,
      ..
    } => {
      let end = match end {
        End::Answered { status, .. } => status.to_string(),
        End::Failed(why) => format!("failed, {why}"),
      };
      format!("{method} {} → {end}, {} ms", bare(address), took.as_millis())
    }
    What::Crashed(crash) => format!("crashed: {:?}, {:?}", crash.of, crash.why),
    What::Stuck => "the page does not answer".to_owned(),
    What::Note(text) => format!("note: {text}"),
    other => format!("{other:?}"),
  };
  format!("[{}] {said}", entry.number)
}

/// How far off it may be when a request began, as a page's scripts tell it on macOS: their clocks are rounded.
const ROUNDED: Duration = Duration::from_millis(2);

/// What is of a person's time is left out where `rest` says how long that is after they did something.
pub(super) async fn log(
  page: &WebPage,
  args: &Value,
  rest: Option<Duration>,
  secrecy: &Secrecy,
) -> Result<Value, Failure> {
  secrecy.learn_soon(page).await;
  let read = page.journal().since(args["since"].as_u64().unwrap_or_default());
  // Of a request, and of what is told late, when it began counts too.
  let began = |entry: &Entry| page.journal().began(entry.number).unwrap_or(entry.time);
  let is_told = |entry: &&Entry| {
    let began = began(entry);
    let is_rounded = cfg!(target_os = "macos") && matches!(entry.what, What::Request { .. });
    let off = if is_rounded { ROUNDED } else { Duration::ZERO };
    // All that lies between: a person may have had the page for less than that.
    let times = [(entry.time, entry.time), (began - off, began + off)];
    rest.is_none_or(|rest| !page.0.hands.was_theirs(&times, rest))
  };
  let clean = |entry: &Entry| {
    let line = line(entry);
    let (number, said) = line.split_once(' ').unwrap_or_default();
    format!("{number} {}", secrecy.clean_entry(entry.number, said.to_owned()))
  };
  let lines: Vec<_> = read.entries.iter().filter(is_told).map(clean).collect();
  let mut said = json!({ "log": lines.join("\n"), "missed": read.missed, "mark": page.journal().mark() });
  if lines.len() < read.entries.len() {
    said["withheld"] = json!(read.entries.len() - lines.len());
  }
  Ok(said)
}

pub(super) fn frames(page: &WebPage) -> Result<Value, Failure> {
  let (stats, way) = (page.frame_stats(), page.frames_way());
  Ok(json!({ "captured": stats.captured, "shown": stats.shown, "way": way.map(|way| format!("{way:?}")) }))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn the_log_gives_no_query() {
    let entry = Entry {
      number: 3,
      time: std::time::SystemTime::now(),
      what: What::Request {
        method: "GET".into(),
        address: "https://a.example/in?token=SECRET#x".into(),
        kind: "Fetch".into(),
        took: Duration::from_millis(12),
        end: End::Failed("net::ERR_FAILED".into()),
      },
    };
    let said = "[3] GET https://a.example/in → failed, net::ERR_FAILED, 12 ms";
    assert_eq!(line(&entry), said);
  }

  #[test]
  fn a_long_page_is_cut_at_the_ends_of_lines() {
    assert_eq!(cut("", 4), [""]);
    assert_eq!(cut("ab\ncd\nef", 6), ["ab\ncd\n", "ef"]);
    assert_eq!(cut("ab\ncd\nef", 5), ["ab\n", "cd\nef"]);
    assert_eq!(cut("їжакєґ", 4), ["їжак", "єґ"]);
  }
}

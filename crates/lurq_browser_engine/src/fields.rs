//! What a `<select>` and the inputs that have a picker ask for (`js/fields.js`), as the app is asked.

use serde_json::Value;

use crate::{ListItem, PickerFor, PickerKind, Reply, Request, Suggestion, kept::reply};

/// Run in each document in a world of its own.
pub(crate) const TAKES: &str = include_str!("js/fields.js");
/// Run in the page's own world.
pub(crate) const SHOWS: &str = include_str!("js/pickers.js");

fn reply_of<T: Send + 'static>(page: u64, give: impl FnOnce(Value) + 'static) -> Option<Reply<T>>
where
  Value: From<T>,
{
  reply(page, move |answer: Option<T>| {
    give(answer.map_or(Value::Null, Value::from))
  })
  .ok()
}

/// `at` is the field, in physical pixels of the page. `give` takes the answer back to it.
pub(crate) fn request(page: u64, said: &Value, at: [f64; 4], give: impl FnOnce(Value) + 'static) -> Option<Request> {
  let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
  let some = |value: &Value| Some(text(value)).filter(|text| !text.is_empty());
  let all = |value: &Value| value.as_array().cloned().unwrap_or_default();
  let kind = match said["kind"].as_str()? {
    "suggest" => {
      let item = |item: &Value| Suggestion {
        value: text(&item["value"]),
        label: some(&item["label"]),
      };
      return Some(Request::Suggestions {
        at,
        items: all(&said["options"]).iter().map(item).collect(),
        active: said["active"].as_u64().map(|number| number as usize),
        reply: reply_of(page, give)?,
      });
    }
    "select" => {
      let item = |item: &Value| ListItem {
        number: item["number"].as_u64().unwrap_or_default() as usize,
        label: text(&item["label"]),
        group: some(&item["group"]),
        enabled: item["enabled"] == true,
        parted: item["parted"] == true,
      };
      return Some(Request::List {
        at,
        items: all(&said["options"]).iter().map(item).collect(),
        chosen: said["chosen"].as_u64().map(|number| number as usize),
        reply: reply_of(page, give)?,
      });
    }
    "date" => PickerKind::Date,
    "month" => PickerKind::Month,
    "week" => PickerKind::Week,
    "time" => PickerKind::Time,
    "datetime-local" => PickerKind::DateTime,
    _ => PickerKind::Color,
  };
  let of = PickerFor {
    at,
    kind,
    value: text(&said["value"]),
    min: some(&said["min"]),
    max: some(&said["max"]),
    step: said["step"].as_str().and_then(|step| step.parse().ok()),
    suggested: all(&said["suggested"]).iter().map(text).collect(),
    required: said["required"] == true,
  };
  let reply = reply_of(page, give)?;
  Some(Request::Picker { of, reply })
}

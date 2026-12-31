use serde_json::Value;

/// What was given to `console.log`, as DevTools shows it on one line.
pub(crate) fn console(given: &[Value]) -> String {
  let mut left = given.iter();
  let mut text = String::new();
  if given.len() > 1
    && let Some(format) = given[0]["value"].as_str().filter(|format| format.contains('%'))
  {
    left.next();
    let mut rest = format;
    while let Some(at) = rest.find('%') {
      text += &rest[..at];
      let kind = rest[at + 1..].chars().next();
      let taken = match kind {
        Some('%') => Some("%".to_owned()),
        Some('s' | 'd' | 'i' | 'f' | 'o' | 'O') => left.next().map(value),
        Some('c') => left.next().map(|_| String::new()),
        _ => None,
      };
      let after = at + 1 + if taken.is_some() { 1 } else { 0 };
      text += taken.as_deref().unwrap_or("%");
      rest = &rest[after..];
    }
    text += rest;
  }
  for given in left {
    if !text.is_empty() {
      text.push(' ');
    }
    text += &value(given);
  }
  text
}

fn value(given: &Value) -> String {
  if let Some(text) = given["value"].as_str() {
    return text.to_owned();
  }
  let preview = &given["preview"];
  if let Some(properties) = preview["properties"].as_array()
    && given["subtype"] != "error"
  {
    let array = preview["subtype"] == "array";
    let mut parts: Vec<_> = properties
      .iter()
      .map(|property| {
        let shown = property["value"].as_str().unwrap_or("…");
        match array {
          true => shown.to_owned(),
          false => format!("{}: {shown}", property["name"].as_str().unwrap_or_default()),
        }
      })
      .collect();
    if preview["overflow"] == true {
      parts.push("…".to_owned());
    }
    let parts = parts.join(", ");
    return if array {
      format!("[{parts}]")
    } else {
      format!("{{{parts}}}")
    };
  }
  match (given["description"].as_str(), &given["value"]) {
    (Some(description), _) => description.to_owned(),
    (None, Value::Null) => given["type"]
      .as_str()
      .filter(|kind| *kind == "undefined")
      .unwrap_or("null")
      .to_owned(),
    (None, value) => value.to_string(),
  }
}

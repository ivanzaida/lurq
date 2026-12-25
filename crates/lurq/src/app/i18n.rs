use std::{
  collections::HashMap,
  sync::{Arc, RwLock},
};

use crate::core::Signal;

const DEFAULT_LOCALE: &str = "en";
const DEFAULT_NAMESPACE: &str = "translation";
#[cfg(feature = "serde")]
const JSON_VALUE_KEY: &str = "$value";

#[derive(Clone)]
pub struct I18n {
  inner: Arc<RwLock<I18nInner>>,
  version_signal: Signal<u64>,
}

struct I18nInner {
  locale: Arc<str>,
  fallback_locale: Arc<str>,
  resources: HashMap<ResourceKey, HashMap<Arc<str>, Arc<str>>>,
  version: u64,
}

#[derive(Clone, PartialEq, Eq, Hash)]
struct ResourceKey {
  locale: Arc<str>,
  namespace: Arc<str>,
}

impl Default for I18n {
  fn default() -> Self {
    Self::new()
  }
}

impl I18n {
  pub fn new() -> Self {
    Self {
      inner: Arc::new(RwLock::new(I18nInner {
        locale: Arc::from(DEFAULT_LOCALE),
        fallback_locale: Arc::from(DEFAULT_LOCALE),
        resources: HashMap::new(),
        version: 0,
      })),
      version_signal: Signal::new(0),
    }
  }

  pub fn locale(&self) -> String {
    self.track_access();
    self.inner.read().unwrap().locale.to_string()
  }

  pub fn set_locale(&self, locale: impl Into<Arc<str>>) {
    let locale = locale.into();
    self.write(|inner| {
      let is_other = inner.locale != locale;
      inner.locale = locale;
      is_other
    });
  }

  pub fn fallback_locale(&self) -> String {
    self.track_access();
    self.inner.read().unwrap().fallback_locale.to_string()
  }

  pub fn set_fallback_locale(&self, locale: impl Into<Arc<str>>) {
    let locale = locale.into();
    self.write(|inner| {
      let is_other = inner.fallback_locale != locale;
      inner.fallback_locale = locale;
      is_other
    });
  }

  pub fn add_resource(
    &self,
    locale: impl Into<Arc<str>>,
    namespace: impl Into<Arc<str>>,
    key: impl Into<Arc<str>>,
    value: impl Into<Arc<str>>,
  ) {
    self.add_resources(locale, namespace, [(key, value)]);
  }

  pub fn add_resources<I, K, V>(&self, locale: impl Into<Arc<str>>, namespace: impl Into<Arc<str>>, values: I)
  where
    I: IntoIterator<Item = (K, V)>,
    K: Into<Arc<str>>,
    V: Into<Arc<str>>,
  {
    let namespace = ResourceKey {
      locale: locale.into(),
      namespace: namespace.into(),
    };
    // Taken before the lock is: they are the app's to make, and may read a text.
    let values: Vec<(Arc<str>, Arc<str>)> = values
      .into_iter()
      .map(|(key, value)| (key.into(), value.into()))
      .collect();
    self.write(|inner| {
      inner.resources.entry(namespace).or_default().extend(values);
      true
    });
  }

  #[cfg(feature = "serde")]
  pub fn add_resources_json(
    &self,
    locale: impl Into<Arc<str>>,
    namespace: impl Into<Arc<str>>,
    path: impl AsRef<std::path::Path>,
  ) -> Result<(), LoadJsonError> {
    let contents = std::fs::read_to_string(path)?;
    let value: serde_json::Value = serde_json::from_str(&contents)?;
    let mut entries = Vec::new();
    flatten_json(&value, &mut String::new(), &mut entries);
    self.add_resources(locale, namespace, entries);
    Ok(())
  }

  #[cfg(feature = "serde")]
  pub fn add_json(
    &self,
    locale: impl Into<Arc<str>>,
    namespace: impl Into<Arc<str>>,
    contents: impl Into<String>,
  ) -> Result<(), LoadJsonError> {
    let value: serde_json::Value = serde_json::from_str(&contents.into())?;
    let mut entries = Vec::new();
    flatten_json(&value, &mut String::new(), &mut entries);
    self.add_resources(locale, namespace, entries);
    Ok(())
  }

  pub fn t(&self, key: &str) -> Arc<str> {
    self.t_ns(DEFAULT_NAMESPACE, key)
  }

  pub fn t_ns(&self, namespace: &str, key: &str) -> Arc<str> {
    self.t_ns_args(namespace, key, std::iter::empty::<(&str, &str)>())
  }

  pub fn t_args<I, K, V>(&self, key: &str, args: I) -> Arc<str>
  where
    I: IntoIterator<Item = (K, V)>,
    K: AsRef<str>,
    V: ToString,
  {
    self.t_ns_args(DEFAULT_NAMESPACE, key, args)
  }

  pub fn t_ns_args<I, K, V>(&self, namespace: &str, key: &str, args: I) -> Arc<str>
  where
    I: IntoIterator<Item = (K, V)>,
    K: AsRef<str>,
    V: ToString,
  {
    self.track_access();
    let args = args
      .into_iter()
      .map(|(key, value)| (key.as_ref().to_owned(), value.to_string()))
      .collect::<Vec<_>>();
    let inner = self.inner.read().unwrap();
    let value = inner
      .lookup(&inner.locale, namespace, key)
      .or_else(|| inner.lookup(&inner.fallback_locale, namespace, key))
      .unwrap_or_else(|| Arc::from(key));
    if args.is_empty() {
      return value;
    }
    interpolate(&value, &args)
  }

  pub(crate) fn track_access(&self) {
    let _ = self.version_signal.get();
  }

  /// Changes the texts with `change`, which says whether anything is another, and tells their readers. The lock is
  /// let go first: a memo or an effect that reads a text runs as the signal is set.
  fn write(&self, change: impl FnOnce(&mut I18nInner) -> bool) {
    let version = {
      let mut inner = self.inner.write().unwrap();
      if !change(&mut inner) {
        return;
      }
      inner.version = inner.version.wrapping_add(1);
      inner.version
    };
    self.version_signal.set(version);
  }
}

impl I18nInner {
  fn lookup(&self, locale: &Arc<str>, namespace: &str, key: &str) -> Option<Arc<str>> {
    let namespace = ResourceKey {
      locale: locale.clone(),
      namespace: Arc::from(namespace),
    };
    self.resources.get(&namespace)?.get(key).cloned()
  }
}

#[cfg(feature = "serde")]
fn flatten_json(value: &serde_json::Value, prefix: &mut String, out: &mut Vec<(String, String)>) {
  match value {
    serde_json::Value::Object(map) => {
      for (key, child) in map {
        if key == JSON_VALUE_KEY {
          push_json_value(child, prefix, out);
          continue;
        }

        let len = prefix.len();
        if !prefix.is_empty() {
          prefix.push('.');
        }
        prefix.push_str(key);
        flatten_json(child, prefix, out);
        prefix.truncate(len);
      }
    }
    other => push_json_value(other, prefix, out),
  }
}

#[cfg(feature = "serde")]
fn push_json_value(value: &serde_json::Value, prefix: &str, out: &mut Vec<(String, String)>) {
  match value {
    serde_json::Value::String(s) => out.push((prefix.to_owned(), s.clone())),
    other => out.push((prefix.to_owned(), other.to_string())),
  }
}

#[cfg(feature = "serde")]
#[derive(Debug)]
pub enum LoadJsonError {
  Io(std::io::Error),
  Parse(serde_json::Error),
}

#[cfg(feature = "serde")]
impl std::fmt::Display for LoadJsonError {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    match self {
      LoadJsonError::Io(err) => write!(f, "failed to read i18n resource file: {err}"),
      LoadJsonError::Parse(err) => write!(f, "failed to parse i18n resource JSON: {err}"),
    }
  }
}

#[cfg(feature = "serde")]
impl std::error::Error for LoadJsonError {
  fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
    match self {
      LoadJsonError::Io(err) => Some(err),
      LoadJsonError::Parse(err) => Some(err),
    }
  }
}

#[cfg(feature = "serde")]
impl From<std::io::Error> for LoadJsonError {
  fn from(err: std::io::Error) -> Self {
    LoadJsonError::Io(err)
  }
}

#[cfg(feature = "serde")]
impl From<serde_json::Error> for LoadJsonError {
  fn from(err: serde_json::Error) -> Self {
    LoadJsonError::Parse(err)
  }
}

/// `template` with each `{{name}}` that names an argument replaced by the argument's value, in one pass over the
/// template: a value is put in as it is, and what it holds is never read as a placeholder. A `{{name}}` that names
/// no argument stays as it is written, and of two arguments of one name the first is the one used.
fn interpolate(template: &str, args: &[(String, String)]) -> Arc<str> {
  let mut filled = String::with_capacity(template.len());
  let mut rest = template;
  while let Some(open) = rest.find("{{") {
    let after = &rest[open + 2..];
    let value = after.find("}}").and_then(|close| {
      let name = &after[..close];
      let (_, value) = args.iter().find(|(key, _)| key == name)?;
      Some((value, close))
    });
    match value {
      Some((value, close)) => {
        filled.push_str(&rest[..open]);
        filled.push_str(value);
        rest = &after[close + 2..];
      }
      // Not a placeholder of an argument: its first brace is text, and the next may open one (`{{{name}}`).
      None => {
        filled.push_str(&rest[..open + 1]);
        rest = &rest[open + 1..];
      }
    }
  }
  filled.push_str(rest);
  Arc::from(filled)
}

#[cfg(test)]
mod tests {
  #[cfg(feature = "serde")]
  use std::collections::HashMap;

  use super::I18n;

  #[test]
  fn resolves_default_namespace_key() {
    let i18n = I18n::new();
    i18n.add_resource("en", "translation", "hello", "Hello");

    assert_eq!(&*i18n.t("hello"), "Hello");
  }

  #[test]
  fn falls_back_to_fallback_locale() {
    let i18n = I18n::new();
    i18n.set_locale("uk");
    i18n.add_resource("en", "translation", "hello", "Hello");

    assert_eq!(&*i18n.t("hello"), "Hello");
  }

  #[test]
  fn interpolates_named_args() {
    let i18n = I18n::new();
    i18n.add_resource("en", "translation", "hello", "Hello, {{name}}");

    assert_eq!(&*i18n.t_args("hello", [("name", "Ada")]), "Hello, Ada");
  }

  #[test]
  fn a_value_that_holds_a_placeholder_is_not_filled() {
    let i18n = I18n::new();
    i18n.add_resource("en", "translation", "title", "{{a}} · {{b}}");

    assert_eq!(&*i18n.t_args("title", [("a", "{{b}}"), ("b", "x")]), "{{b}} · x");
    // The order the arguments are given in changes nothing.
    assert_eq!(&*i18n.t_args("title", [("b", "x"), ("a", "{{b}}")]), "{{b}} · x");
    // A value that names its own placeholder is put in once.
    assert_eq!(&*i18n.t_args("title", [("a", "{{a}}"), ("b", "x")]), "{{a}} · x");
  }

  #[test]
  fn a_placeholder_of_no_argument_stays_as_it_is_written() {
    let i18n = I18n::new();
    i18n.add_resource("en", "translation", "line", "{{a}} {{missing}} {{{a}} {{a");

    assert_eq!(&*i18n.t_args("line", [("a", "1")]), "1 {{missing}} {1 {{a");
  }

  #[test]
  fn a_placeholder_written_twice_is_filled_twice() {
    let i18n = I18n::new();
    i18n.add_resource("en", "translation", "twice", "{{name}}, {{name}}!");

    assert_eq!(&*i18n.t_args("twice", [("name", "Ada")]), "Ada, Ada!");
  }

  #[cfg(feature = "serde")]
  #[test]
  fn flattens_nested_json_value_keys() {
    let value = serde_json::json!({
      "settings": {
        "audio": {
          "input": {
            "$value": "INPUT",
            "device": "Input device"
          }
        }
      }
    });
    let mut entries = Vec::new();

    super::flatten_json(&value, &mut String::new(), &mut entries);

    let entries = entries.into_iter().collect::<HashMap<_, _>>();
    assert_eq!(entries.get("settings.audio.input").map(String::as_str), Some("INPUT"));
    assert_eq!(
      entries.get("settings.audio.input.device").map(String::as_str),
      Some("Input device")
    );
  }
}

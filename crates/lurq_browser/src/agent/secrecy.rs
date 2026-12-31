//! What was written in fields for passwords, codes and cards, and not by the agent, left out of all that it is told.

use std::{
  collections::{HashMap, HashSet},
  time::Duration,
};

use lurq_browser_engine::{Held, Secrets};
use serde_json::{Value, json};

use super::{Answer, FULL, Failure, Tool, desk::first, reads::in_time, sys};
use crate::WebPage;

const HIDDEN: &str = "•••";
/// A page that a script holds says nothing of its fields, and its log is told all the same.
const SOON: Duration = Duration::from_secs(1);
const IN_SIGHT: &str = "no picture is given: what was written in a field for a password, a code or a card, and not by you, can \
                        be seen in it. Read the page instead, or scroll until it is out of sight";

/// The secrets of every page of a desk: a sign-in in a window is told to the page that opened it. `None` where the app
/// hides nothing.
pub(super) struct Secrecy(Option<Vec<Secrets>>);

fn letters(text: &mut String, clean: impl Fn(&Secrets, &str) -> String, of: &[Secrets]) {
  for secrets in of {
    *text = clean(secrets, text);
  }
}

impl Secrecy {
  pub fn new(hides: bool, pages: impl IntoIterator<Item = WebPage>) -> Self {
    let of = |page: WebPage| page.0.page.secrets().clone();
    Self(hides.then(|| pages.into_iter().map(of).collect()))
  }

  pub fn and(mut self, other: Self) -> Self {
    if let (Some(all), Some(more)) = (&mut self.0, other.0) {
      all.extend(more);
    }
    self
  }

  fn all(&self) -> &[Secrets] {
    self.0.as_deref().unwrap_or_default()
  }

  pub fn clean(&self, mut text: String) -> String {
    letters(&mut text, |secrets, text| secrets.clean(text).into_owned(), self.all());
    text
  }

  /// A line of the log, by the number of its entry.
  pub fn clean_entry(&self, number: u64, mut text: String) -> String {
    letters(
      &mut text,
      |secrets, text| secrets.clean_entry(number, text).into_owned(),
      self.all(),
    );
    text
  }

  /// Asks the page what its fields hold, for what no event told of.
  async fn held(&self, page: &WebPage, whole: Option<bool>) -> Result<Held, Failure> {
    match self.0 {
      Some(_) => in_time(page, page.0.page.held(whole)).await,
      None => Ok(Held::default()),
    }
  }

  pub async fn learn(&self, page: &WebPage) -> Result<(), Failure> {
    self.held(page, None).await.map(drop)
  }

  /// The same for what is told of a page that may not answer.
  pub async fn learn_soon(&self, page: &WebPage) {
    first(self.held(page, None), page.after(SOON)).await;
  }

  pub async fn is_out_of_sight(&self, page: &WebPage, whole: bool) -> Result<(), Failure> {
    let held = self.held(page, Some(whole)).await?;
    let says = |secrets: &Secrets| held.texts.iter().any(|texts| secrets.are_in(texts));
    match held.is_seen || self.all().iter().any(says) {
      true => Err(IN_SIGHT.into()),
      false => Ok(()),
    }
  }

  /// A page as it was read, and the frames in it.
  pub async fn hide_in<'a>(
    &self,
    page: &WebPage,
    trees: impl IntoIterator<Item = &'a mut Value>,
  ) -> Result<(), Failure> {
    let held = self.held(page, None).await?;
    let fields = sys::nodes(page, held.fields);
    trees.into_iter().for_each(|tree| self.hide_in_tree(tree, &fields));
    Ok(())
  }

  fn hide_in_tree(&self, tree: &mut Value, fields: &HashSet<u64>) {
    let Some(nodes) = tree["nodes"].as_array_mut().filter(|_| !self.all().is_empty()) else {
      return;
    };
    for node in &mut *nodes {
      if node["backendDOMNodeId"]
        .as_u64()
        .is_some_and(|node| fields.contains(&node))
      {
        node["value"] = json!({ "value": HIDDEN });
        node["childIds"] = json!([]);
      }
      for part in ["/name/value", "/value/value"] {
        let Some(said) = node.pointer_mut(part) else { continue };
        let text = match said {
          Value::String(text) => std::mem::take(text),
          Value::Number(number) => number.to_string(),
          _ => continue,
        };
        *said = self.clean(text).into();
      }
    }
    // Each letter may be in an element of its own.
    let in_order = texts_of(nodes);
    let text = |at: &usize| nodes[*at]["name"]["value"].as_str().unwrap_or_default().to_owned();
    let mut texts: Vec<_> = in_order.iter().map(text).collect();
    self.all().iter().for_each(|secrets| secrets.clean_all(&mut texts));
    for (at, text) in in_order.into_iter().zip(texts) {
      nodes[at]["name"] = json!({ "value": text });
    }
  }

  /// An answer of a tool. What it was given for by a right of its own is left as it is.
  pub fn hide(&self, tool: Option<Tool>, said: Result<Answer, Failure>) -> Result<Answer, Failure> {
    let is_full = tool.is_some_and(|tool| tool.scope() == FULL);
    let kept = match tool {
      Some(Tool::Cookies | Tool::Storage) => return said,
      Some(Tool::Script | Tool::Cdp) => "value",
      // These were cleaned line by line, and before they were cut.
      Some(Tool::Read) => "text",
      Some(Tool::Log) => "log",
      _ => "",
    };
    match said {
      Ok(Answer::Json(mut said)) => {
        let whole = said.get_mut(kept).map(Value::take);
        self.hide_all(&mut said);
        if let Some(whole) = whole {
          said[kept] = whole;
        }
        Ok(Answer::Json(said))
      }
      Err(why) if !is_full => Err(why.saying(|says| self.clean(says.to_owned()))),
      said => said,
    }
  }

  fn hide_all(&self, said: &mut Value) {
    match said {
      Value::String(text) => *text = self.clean(std::mem::take(text)),
      Value::Array(all) => all.iter_mut().for_each(|said| self.hide_all(said)),
      Value::Object(all) => all.values_mut().for_each(|said| self.hide_all(said)),
      _ => {}
    }
  }

  /// What the agent wrote by an act that was done is its own to read.
  pub fn agent_did(&self, tool: Option<Tool>, args: &Value, said: &Result<Answer, Failure>) {
    if said.is_ok() && tool.is_some_and(|tool| tool == Tool::Open || tool.is_act()) {
      for text in ["text", "address", "option"]
        .iter()
        .filter_map(|name| args[*name].as_str())
      {
        self.all().iter().for_each(|secrets| secrets.wrote(text));
      }
    }
  }
}

/// Where the texts are among the nodes, in the order of the page.
fn texts_of(nodes: &[Value]) -> Vec<usize> {
  let by_id: HashMap<_, _> = nodes
    .iter()
    .enumerate()
    .filter_map(|(at, node)| Some((node["nodeId"].as_str()?, at)))
    .collect();
  let (mut texts, mut left) = (Vec::new(), vec![0]);
  while let Some(at) = left.pop() {
    let Some(node) = nodes.get(at) else { continue };
    if node["role"]["value"] == "StaticText" {
      texts.push(at);
      continue;
    }
    let children = node["childIds"].as_array().into_iter().flatten().rev();
    left.extend(children.filter_map(|id| by_id.get(id.as_str()?)));
  }
  texts
}

/// While it is there, what comes to a field as the agent wrote it is the agent's.
pub(super) struct Writes<'a>(Option<&'a WebPage>);

impl<'a> Writes<'a> {
  pub async fn begin(page: &'a WebPage, tool: Tool, args: &Value) -> Self {
    let text = match tool {
      Tool::Type => args["text"].as_str(),
      Tool::Key => args["key"].as_str().and_then(letter_of),
      _ => None,
    };
    let Some(text) = text else { return Self(None) };
    first(page.0.page.agent_writes(Some(text.to_owned())), page.after(SOON)).await;
    Self(Some(page))
  }
}

impl Drop for Writes<'_> {
  fn drop(&mut self) {
    if let Some(page) = self.0 {
      drop(page.0.page.agent_writes(None));
    }
  }
}

fn letter_of(keys: &str) -> Option<&str> {
  match keys.rsplit('+').next()? {
    "Space" => Some(" "),
    "" => Some("+"),
    key => (key.chars().count() == 1).then_some(key),
  }
}

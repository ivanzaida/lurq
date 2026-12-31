//! What an agent reads and does in a page of WebKit, which has no DevTools protocol: by a script in each document, in a
//! world the page has no part in, and by the input a person has.

use std::{
  collections::{HashMap, HashSet},
  sync::{Arc, Mutex},
};

use lurq_browser_engine::{Button, Input, Modifiers, Mouse};
use serde_json::{Value, json};

use super::{
  Failure,
  outline::Frames,
  reads::{eval, in_time},
};
use crate::WebPage;

const TREE: &str = include_str!("tree.js");
/// As `Input` has it: 120 are 100 pixels.
const WHEEL: f64 = 1.2;

/// The nodes of a page by the numbers an agent is told: each document counts its own.
#[derive(Default)]
pub(crate) struct Known(Mutex<Numbers>);

#[derive(Default)]
struct Numbers {
  last: u64,
  told: HashMap<(Arc<str>, u64), u64>,
  nodes: HashMap<u64, (Arc<str>, u64)>,
}

impl Numbers {
  fn of(&mut self, document: &Arc<str>, own: u64) -> u64 {
    let node = (document.clone(), own);
    if let Some(told) = self.told.get(&node) {
      return *told;
    }
    self.last += 1;
    self.told.insert(node.clone(), self.last);
    self.nodes.insert(self.last, node);
    self.last
  }

  /// Another document has nodes of its own.
  fn leaves_only(&mut self, documents: &[Arc<str>]) {
    self.told.retain(|(document, _), _| documents.contains(document));
    self.nodes.retain(|_, (document, _)| documents.contains(document));
  }

  fn number(&mut self, document: &Arc<str>, tree: &mut Value) {
    for node in tree["nodes"].as_array_mut().into_iter().flatten() {
      if let Some(own) = node["backendDOMNodeId"].as_u64() {
        node["backendDOMNodeId"] = json!(self.of(document, own));
      }
    }
  }
}

async fn ask(page: &WebPage, document: &str, asked: &str) -> Result<Value, Failure> {
  in_time(page, page.0.page.ask_frame(document, asked)).await
}

/// Of a function of the script's that says what a node said, or threw. Once it was called it may have done something.
async fn of_node(page: &WebPage, node: u64, does: &str, with: &str) -> Result<Value, Failure> {
  let found = page.0.known.0.lock().unwrap().nodes.get(&node).cloned();
  let (document, own) = found.ok_or_else(|| format!("there is no node {node}: read the page again"))?;
  let called = ask(page, &document, &format!("{does}({own}{with})")).await;
  let mut said = called.map_err(Failure::begun)?;
  match said["thrown"].as_str() {
    Some(thrown) => Err(Failure::from(thrown).begun()),
    None => Ok(said["said"].take()),
  }
}

/// Calls a function on a node, and says what it returned.
pub(super) async fn run_on(page: &WebPage, node: u64, function: &str, with: Value) -> Result<Value, Failure> {
  of_node(page, node, "lurqRun", &format!(", {function}, {with}")).await
}

/// What the page says of itself, and each frame in it.
pub(super) async fn trees(page: &WebPage) -> Result<(Value, Frames), Failure> {
  let documents = in_time(page, page.0.page.frames()).await?;
  let documents: Vec<Arc<str>> = documents.into_iter().map(Arc::from).collect();
  let read = format!("({TREE}, lurqRead())");
  // All at once: a frame that does not answer holds none of the others.
  let all = |asked: &str| -> Vec<_> {
    let ask = |document: &Arc<str>| (document.clone(), page.0.page.ask_frame(document, asked));
    documents.iter().map(ask).collect()
  };
  let mut trees = Vec::new();
  for (document, tree) in all(&read) {
    match in_time(page, tree).await {
      Ok(tree) => trees.push((document, tree)),
      Err(error) if trees.is_empty() => return Err(error),
      // A frame may be gone since.
      Err(_) => {}
    }
  }
  let mut around = HashMap::new();
  for (document, within) in all("lurqWithin()") {
    if let Ok(within) = in_time(page, within).await
      && let (Some(by), Some(node)) = (within[0].as_str(), within[1].as_u64())
    {
      around.insert(document, (Arc::from(by), node));
    }
  }
  let mut known = page.0.known.0.lock().unwrap();
  known.leaves_only(&documents);
  for (document, tree) in &mut trees {
    known.number(document, tree);
  }
  let mut trees = trees.into_iter();
  let (_, own) = trees.next().ok_or("the page has no document yet")?;
  let within = trees.filter_map(|(document, tree)| {
    let (by, node) = around.get(&document)?;
    Some((known.of(by, *node), tree))
  });
  Ok((own, within.collect()))
}

/// The fields' numbers in the tree, by those their documents gave them.
pub(super) fn nodes(page: &WebPage, fields: Vec<(String, u64)>) -> HashSet<u64> {
  let mut known = page.0.known.0.lock().unwrap();
  let of = |(document, own): (String, u64)| known.of(&Arc::from(document), own);
  fields.into_iter().map(of).collect()
}

/// A JPEG of what is in view, or of the whole page, no taller than so.
pub(super) async fn picture(page: &WebPage, whole: Option<f64>) -> Result<Vec<u8>, Failure> {
  in_time(page, page.0.page.picture(whole)).await
}

fn point(said: &Value) -> Option<(f64, f64)> {
  Some((said[0].as_f64()?, said[1].as_f64()?))
}

/// The middle of a node, brought into view.
pub(super) async fn middle(page: &WebPage, node: u64) -> Result<(f64, f64), Failure> {
  let said = of_node(page, node, "lurqMiddle", "").await;
  point(&said.map_err(Failure::not_begun)?).ok_or_else(|| "the node has no box".into())
}

pub(super) async fn middle_of_view(page: &WebPage) -> Result<(f64, f64), Failure> {
  let said = eval(page, "[innerWidth / 2, innerHeight / 2]").await?;
  point(&said).ok_or_else(|| "the page has no size".into())
}

async fn mouse(page: &WebPage, at: (f64, f64), all: &[Mouse]) -> Result<(), Failure> {
  let (x, y) = in_time(page, page.0.page.pixel_of(at)).await?;
  for what in all {
    page.0.page.input(Input::Mouse {
      x,
      y,
      held: matches!(what, Mouse::Down { .. }).then_some(Button::Left),
      modifiers: Modifiers::default(),
      what: *what,
    });
  }
  took(page).await
}

pub(super) async fn press(page: &WebPage, at: (f64, f64), twice: bool) -> Result<(), Failure> {
  let button = Button::Left;
  let (down, up) = (|double| Mouse::Down { button, double }, Mouse::Up { button });
  let all = [Mouse::Move, down(false), up, down(true), up];
  mouse(page, at, if twice { &all } else { &all[..3] }).await
}

/// By so many pixels, right and down.
pub(super) async fn wheel(page: &WebPage, at: (f64, f64), (right, down): (f64, f64)) -> Result<(), Failure> {
  let side = |side: f64| (side * WHEEL).round() as i32;
  let wheel = Mouse::Wheel {
    x: side(right),
    y: side(-down),
  };
  mouse(page, at, &[Mouse::Move, wheel]).await
}

/// Gives a field the focus, with all it holds chosen.
pub(super) async fn select_all(page: &WebPage, node: u64) -> Result<(), Failure> {
  let select = "function () { this.focus(); this.select ? this.select() : getSelection().selectAllChildren(this) }";
  run_on(page, node, select, json!([])).await.map(drop)
}

pub(super) async fn insert(page: &WebPage, text: &str) -> Result<(), Failure> {
  page.0.page.input(Input::Text(text.to_owned()));
  took(page).await
}

/// The page answers after it took the keys and the presses it was given.
pub(super) async fn took(page: &WebPage) -> Result<(), Failure> {
  in_time(page, page.0.page.takes()).await.map_err(Failure::begun)
}

/// An error says why it did not load.
pub(super) async fn load(page: &WebPage, address: &str) -> Result<(), Failure> {
  let said = in_time(page, page.0.page.load(address)).await;
  said.map_err(Failure::begun)?.map_err(|why| Failure::from(why).begun())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_node_keeps_its_number_until_its_document_is_gone() {
    let (page, frame) = (Arc::from("page"), Arc::from("frame"));
    let mut numbers = Numbers::default();
    assert_eq!(
      (numbers.of(&page, 1), numbers.of(&frame, 1), numbers.of(&page, 1)),
      (1, 2, 1)
    );
    let mut tree = json!({ "nodes": [{ "nodeId": "root" }, { "backendDOMNodeId": 2 }, { "backendDOMNodeId": 1 }] });
    numbers.number(&page, &mut tree);
    assert_eq!(
      (
        &tree["nodes"][1]["backendDOMNodeId"],
        &tree["nodes"][2]["backendDOMNodeId"]
      ),
      (&json!(3), &json!(1))
    );
    numbers.leaves_only(std::slice::from_ref(&frame));
    assert_eq!(
      (numbers.nodes.len(), numbers.of(&frame, 1), numbers.of(&page, 1)),
      (1, 2, 4)
    );
  }
}

//! What a screen reader is given of the gallery: every page's semantic tree, built with no window. What can be used
//! (it takes the focus, or a press does something) says what it is and what it is called.
//!
//! A page that fails here has a control with no words: an icon alone with no label, a box that takes a press and says
//! no role. The component is given its name by its `label(..)`, or by the engine's `.semantics(..)`.
//! `NARROW_PAGES=/button,/table cargo test -p gallery spoken -- --nocapture` reads those pages alone.

use std::time::{Duration, Instant};

use lurq::{
  a11y::{A11yNode, A11yTree, Role},
  layout::Direction,
};

use crate::{
  narrow::{WIDE, only, settled},
  pages::PAGES,
};

/// What `node` lacks, if it can be used and lacks something.
fn fault(node: &A11yNode) -> Option<&'static str> {
  if !node.actions.focus && !node.actions.click {
    return None;
  }
  if node.role().is_none() {
    return Some("no role");
  }
  // What holds other elements is read by them, and a field shown bare for its look is named by the app that uses it.
  if matches!(
    node.role(),
    Some(
      Role::Cell
        | Role::ComboBox
        | Role::Document
        | Role::GridCell
        | Role::Group
        | Role::Main
        | Role::Row
        | Role::SearchBox
        | Role::Slider
        | Role::SpinButton
        | Role::TextBox
    )
  ) {
    return None;
  }
  node
    .name
    .as_deref()
    .is_none_or(|name| name.trim().is_empty())
    .then_some("no name")
}

/// The controls of `tree` that lack a role or a name, each with what it is in, to find it by.
fn faults(tree: &A11yTree) -> Vec<String> {
  fn visit(tree: &A11yTree, node: &A11yNode, within: &mut Vec<String>, lines: &mut Vec<String>) {
    let role = node.role().map_or("?", |role| role.as_str());
    // The root holds the window's elements, and is called by the window's title.
    if Some(node.id) != tree.root
      && let Some(lacks) = fault(node)
    {
      let from = within.len().saturating_sub(4);
      let [x, y, width, height] = node.bounds.unwrap_or_default();
      lines.push(format!(
        "{lacks}: {role} at {x:.0},{y:.0} ({width:.0} by {height:.0}) in {}",
        within[from..].join(" > ")
      ));
    }
    within.push(format!("{role} {:?}", node.name.as_deref().unwrap_or_default()));
    for child in &node.children {
      if let Some(child) = tree.get(*child) {
        visit(tree, child, within, lines);
      }
    }
    within.pop();
  }
  let mut lines = Vec::new();
  if let Some(root) = tree.root.and_then(|root| tree.get(root)) {
    visit(tree, root, &mut Vec::new(), &mut lines);
  }
  lines
}

#[test]
fn everything_that_can_be_used_is_spoken() {
  let only = only();
  let mut lines = Vec::new();
  let mut slowest = (Duration::ZERO, "", 0);
  for page in PAGES {
    if only
      .as_ref()
      .is_some_and(|only| !only.iter().any(|named| named == page.path))
    {
      continue;
    }
    let (tree, _app, _) = settled(page.path, WIDE, Direction::Ltr);
    let started = Instant::now();
    let semantic = tree.accessibility_tree();
    let took = started.elapsed();
    if took > slowest.0 {
      slowest = (took, page.path, semantic.nodes.len());
    }
    lines.extend(
      faults(&semantic)
        .into_iter()
        .map(|line| format!("{}: {line}", page.path)),
    );
  }
  eprintln!(
    "the slowest semantic tree: {:?} for {} elements on {}",
    slowest.0, slowest.2, slowest.1
  );
  assert!(
    lines.is_empty(),
    "{} controls say too little of themselves:\n{}",
    lines.len(),
    lines.join("\n")
  );
}

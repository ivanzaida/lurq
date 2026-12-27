//! The semantic tree of a window, what changes of it, and what an assistive tool's actions do.
// The check box of `components`, a node of a kind of its own, is what is toggled without a handler.
#![allow(deprecated)]

use std::sync::{
  Arc,
  atomic::{AtomicUsize, Ordering},
};

use super::{A11yAction, Role, Semantics};
use crate::{
  app::{App, Tree},
  components::{Button, Checkbox, Column, Row, Text, TextInput},
  core::{NodeId, Signal},
};

fn mounted(root: impl Into<crate::node::Element>) -> (Tree, App) {
  let mut tree = Tree::new();
  let mut app = App::new();
  tree.resize(400, 300);
  tree.set_root(root);
  tree.pass_headless(&mut app);
  (tree, app)
}

fn id_of(tree: &Tree, role: Role, name: &str) -> NodeId {
  let semantic = tree.accessibility_tree();
  semantic
    .walk()
    .into_iter()
    .find(|node| node.role() == Some(role) && node.name.as_deref() == Some(name))
    .unwrap_or_else(|| panic!("no {role} {name:?} in\n{}", semantic.outline()))
    .id
}

#[test]
fn boxes_are_left_out_and_what_they_hold_is_lifted() {
  let (tree, _app) = mounted(
    Column::new()
      .child(Text::new("Settings").semantics(Semantics::new(Role::Heading).level(1)))
      .child(
        Row::new()
          .child(Button::new("Save"))
          .child(Text::new("Decoration").semantics(Semantics::none().hidden(true))),
      )
      .child(TextInput::new(Signal::new(String::new())).placeholder("Name")),
  );
  let outline = tree.accessibility_tree().outline();
  assert_eq!(
    outline, "- root\n  - heading \"Settings\" level=1\n  - button \"Save\"\n  - textbox \"Name\" value=\n",
    "{outline}"
  );
}

#[test]
fn what_a_button_holds_is_its_name_not_elements_of_its_own() {
  let (tree, _app) = mounted(Column::new().child(Button::new("Save")));
  let semantic = tree.accessibility_tree();
  let save = semantic.get(id_of(&tree, Role::Button, "Save")).unwrap();
  assert!(save.children.is_empty());
  assert!(save.actions.click && save.actions.focus);
  assert!(
    save
      .bounds
      .is_some_and(|[_, _, width, height]| width > 0.0 && height > 0.0)
  );
}

thread_local! {
  static OPEN: std::cell::RefCell<Option<Signal<bool>>> = const { std::cell::RefCell::new(None) };
}

/// A menu button whose being open is a signal of its own, beside a button that does not change.
struct Changing {
  open: Signal<bool>,
}

impl crate::app::component::Component for Changing {
  type Props = ();

  fn create(ctx: &mut crate::app::ctx::Ctx) -> Self {
    let open = ctx.signal(false);
    OPEN.with(|slot| *slot.borrow_mut() = Some(open.clone()));
    Self { open }
  }

  fn render(&self, _ctx: &mut crate::app::ctx::Ctx) -> impl Into<crate::node::Element> {
    Column::new()
      .child(Button::new("Menu").semantics(Semantics::none().expanded(self.open.get())))
      .child(Text::new("Draft"))
      .child(Button::new("Save"))
  }
}

#[test]
fn an_element_keeps_its_id_across_renders_and_only_what_changed_is_sent() {
  let mut tree = Tree::new();
  let mut app = App::new();
  tree.resize(400, 300);
  tree.mount_root::<Changing>(&mut app, ());
  tree.pass_headless(&mut app);
  let before = tree.accessibility_tree();
  let menu = id_of(&tree, Role::Button, "Menu");
  let save = id_of(&tree, Role::Button, "Save");

  OPEN.with(|slot| slot.borrow().clone()).unwrap().set(true);
  tree.pass_headless(&mut app);
  let after = tree.accessibility_tree();
  assert_eq!(
    id_of(&tree, Role::Button, "Menu"),
    menu,
    "the same element, the same id"
  );
  assert_eq!(id_of(&tree, Role::Button, "Save"), save);

  let update = before.update_to(&after);
  let changed: Vec<_> = update.nodes.iter().map(|node| node.id).collect();
  assert_eq!(changed, [menu], "{update:?}");
  assert!(update.removed.is_empty());
  assert_eq!(after.get(menu).unwrap().semantics.expanded, Some(true));
}

#[test]
fn a_click_presses_a_button_and_toggles_a_check_box() {
  let presses = Arc::new(AtomicUsize::new(0));
  let checked = Signal::new(false);
  let (mut tree, mut app) = mounted(
    Column::new()
      .child(Button::new("Save").on_click({
        let presses = presses.clone();
        move |_| {
          presses.fetch_add(1, Ordering::SeqCst);
        }
      }))
      .child(Checkbox::new(checked.clone()).semantics(Semantics::none().name("Remember"))),
  );
  let save = id_of(&tree, Role::Button, "Save");
  assert!(tree.perform_accessibility_action(save, A11yAction::Click));
  assert_eq!(presses.load(Ordering::SeqCst), 1);

  let remember = id_of(&tree, Role::CheckBox, "Remember");
  assert!(tree.perform_accessibility_action(remember, A11yAction::Click));
  tree.pass_headless(&mut app);
  assert!(checked.get_untracked());
  let semantic = tree.accessibility_tree();
  assert_eq!(
    semantic.get(remember).unwrap().semantics.checked,
    Some(super::Toggled::True)
  );
}

#[test]
fn focus_and_a_value_reach_a_text_box() {
  let value = Signal::new(String::new());
  let (mut tree, mut app) = mounted(Column::new().child(TextInput::new(value.clone()).placeholder("Name")));
  let name = id_of(&tree, Role::TextBox, "Name");
  assert!(tree.perform_accessibility_action(name, A11yAction::Focus));
  tree.pass_headless(&mut app);
  assert_eq!(tree.accessibility_tree().focus, Some(name));

  assert!(tree.perform_accessibility_action(name, A11yAction::SetValue("Ivan".into())));
  tree.pass_headless(&mut app);
  assert_eq!(value.get_untracked(), "Ivan");
  assert_eq!(
    tree.accessibility_tree().get(name).unwrap().semantics.value.as_deref(),
    Some("Ivan")
  );
}

#[test]
fn a_disabled_element_takes_no_action_but_the_focus_and_view() {
  let presses = Arc::new(AtomicUsize::new(0));
  let (mut tree, _app) = mounted(
    Column::new().child(
      Button::new("Save")
        .semantics(Semantics::none().disabled(true))
        .on_click({
          let presses = presses.clone();
          move |_| {
            presses.fetch_add(1, Ordering::SeqCst);
          }
        }),
    ),
  );
  let save = id_of(&tree, Role::Button, "Save");
  assert!(!tree.accessibility_tree().get(save).unwrap().actions.click);
  assert!(!tree.perform_accessibility_action(save, A11yAction::Click));
  assert_eq!(presses.load(Ordering::SeqCst), 0);
  assert!(tree.perform_accessibility_action(save, A11yAction::ScrollIntoView));
}

fn text_of(tree: &Tree, id: NodeId) -> super::A11yText {
  tree
    .accessibility_tree()
    .get(id)
    .unwrap()
    .text
    .clone()
    .expect("a text input's text")
}

#[test]
fn a_text_box_says_its_text_as_runs_with_its_words_and_where_each_character_is() {
  let (tree, _app) =
    mounted(Column::new().child(TextInput::new(Signal::new("Hello big world".into())).placeholder("Name")));
  let name = id_of(&tree, Role::TextBox, "Name");
  let text = text_of(&tree, name);
  assert_eq!(text.runs.len(), 1);
  let run = &text.runs[0];
  assert_eq!(run.text, "Hello big world");
  assert_eq!(run.character_lengths, vec![1; 15]);
  assert_eq!(run.word_starts, [0, 6, 10]);
  assert!(
    run.positions.windows(2).all(|pair| pair[1] > pair[0]),
    "{:?}",
    run.positions
  );
  assert!(run.widths.iter().all(|width| *width > 0.0));
  let input = tree.accessibility_tree().get(name).unwrap().bounds.unwrap();
  // The glyphs' band may be taller than the box's line, about its middle: the run's middle is in the box.
  let middle = run.bounds[1] + run.bounds[3] / 2.0;
  assert!(
    run.bounds[0] >= input[0] && (input[1]..input[1] + input[3]).contains(&middle),
    "in the box: {:?} in {input:?}",
    run.bounds
  );
}

#[test]
fn a_line_of_hebrew_runs_right_to_left_from_its_right_edge() {
  let (tree, _app) = mounted(Column::new().child(TextInput::new(Signal::new("שלום עולם".into())).placeholder("Name")));
  let text = text_of(&tree, id_of(&tree, Role::TextBox, "Name"));
  let [run] = &text.runs[..] else {
    panic!("one line: {:?}", text.runs);
  };
  assert!(run.right_to_left);
  assert!(
    run.positions[0].abs() < 0.5,
    "the first at the right edge: {:?}",
    run.positions
  );
  assert!(
    run.positions.windows(2).all(|pair| pair[1] > pair[0]),
    "{:?}",
    run.positions
  );
}

#[test]
fn controls_names_elements_by_their_ids_and_only_those_in_the_tree() {
  let (tree, _app) = mounted(
    Column::new()
      .child(Button::new("Menu").semantics(Semantics::none().controls("drawer gone")))
      .child(
        Column::new()
          .id("drawer")
          .semantics(Semantics::new(Role::Navigation).name("Pages"))
          .child(Text::new("Home")),
      ),
  );
  let semantic = tree.accessibility_tree();
  let menu = semantic.get(id_of(&tree, Role::Button, "Menu")).unwrap();
  assert_eq!(menu.controls, [id_of(&tree, Role::Navigation, "Pages")]);
}

#[test]
fn a_line_break_ends_its_line_and_the_next_line_is_a_run_of_its_own() {
  let (tree, _app) = mounted(
    Column::new().child(
      TextInput::new(Signal::new("one\ntwo".into()))
        .multiline()
        .placeholder("Notes"),
    ),
  );
  let text = text_of(&tree, id_of(&tree, Role::TextBox, "Notes"));
  let runs: Vec<_> = text.runs.iter().map(|run| run.text.as_str()).collect();
  assert_eq!(runs, ["one\n", "two"]);
  assert_eq!(text.runs[0].widths.last(), Some(&0.0), "the break has no width");
  assert!(
    text.runs[1].bounds[1] > text.runs[0].bounds[1],
    "the second line is under the first"
  );
}

#[test]
fn a_tool_selects_text_and_types_in_place_of_it_as_a_person_does() {
  let value = Signal::new("Hello world".to_owned());
  let heard = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
  let told = heard.clone();
  let (mut tree, mut app) = mounted(
    Column::new().child(
      TextInput::new(value.clone())
        .placeholder("Greeting")
        .on_input(move |event: crate::app::events::TextInputEvent| told.lock().unwrap().push(event.new_value.clone())),
    ),
  );
  let greeting = id_of(&tree, Role::TextBox, "Greeting");
  let at = |character| super::A11yTextPosition { run: 0, character };
  assert!(tree.perform_accessibility_action(
    greeting,
    A11yAction::SetSelection {
      anchor: at(6),
      focus: at(11)
    }
  ));
  tree.pass_headless(&mut app);
  let text = text_of(&tree, greeting);
  assert_eq!((text.anchor, text.focus), (at(6), at(11)));

  assert!(tree.perform_accessibility_action(greeting, A11yAction::ReplaceSelectedText("there".into())));
  tree.pass_headless(&mut app);
  assert_eq!(value.get_untracked(), "Hello there");
  assert_eq!(text_of(&tree, greeting).focus, at(11), "the caret after what was typed");

  assert!(tree.perform_accessibility_action(greeting, A11yAction::SetValue("Bye".into())));
  tree.pass_headless(&mut app);
  assert_eq!(value.get_untracked(), "Bye");
  assert_eq!(
    *heard.lock().unwrap(),
    ["Hello there", "Bye"],
    "the app hears both as input"
  );
}

#[test]
fn a_line_longer_than_a_run_holds_goes_on_in_the_next() {
  let long = "word ".repeat(80);
  let (tree, _app) = mounted(Column::new().child(TextInput::new(Signal::new(long.clone())).placeholder("Long")));
  let text = text_of(&tree, id_of(&tree, Role::TextBox, "Long"));
  assert!(text.runs.len() >= 2, "{} runs", text.runs.len());
  assert!(text.runs.iter().all(|run| run.character_lengths.len() <= 255));
  assert!(!text.runs[0].continues && text.runs[1].continues);
  let joined: String = text.runs.iter().map(|run| run.text.as_str()).collect();
  assert_eq!(joined, long);
  // The place of a byte and the byte of a place agree, across the runs.
  let place = text.position_of(300);
  assert_eq!(text.index_of(place), 300);
}

#[test]
fn an_alert_cuts_in_and_a_status_waits_its_turn() {
  let (tree, _app) = mounted(
    Column::new()
      .child(Text::new("Could not connect").semantics(Semantics::new(Role::Alert)))
      .child(Text::new("Saved").semantics(Semantics::new(Role::Status)))
      .child(Text::new("Plain")),
  );
  let semantic = tree.accessibility_tree();
  let live = |name: &str| {
    semantic
      .walk()
      .into_iter()
      .find(|node| node.name.as_deref() == Some(name))
      .and_then(|node| node.semantics.live)
  };
  assert_eq!(live("Could not connect"), Some(super::Live::Assertive));
  assert_eq!(live("Saved"), Some(super::Live::Polite));
  assert_eq!(live("Plain"), None);
}

#[test]
fn a_box_that_says_it_is_live_is_kept_and_what_comes_into_it_is_in_it() {
  let (tree, _app) = mounted(
    Column::new().child(
      Row::new()
        .semantics(Semantics::none().live(super::Live::Polite))
        .child(Text::new("Enter an email")),
    ),
  );
  let semantic = tree.accessibility_tree();
  let region = semantic
    .walk()
    .into_iter()
    .find(|node| node.semantics.live == Some(super::Live::Polite))
    .expect("the live box is an element");
  let text = semantic.get(region.children[0]).unwrap();
  assert_eq!(text.name.as_deref(), Some("Enter an email"));
}

#[test]
fn what_a_window_says_by_itself_is_a_status_that_comes_anew_each_time() {
  let (mut tree, mut app) = mounted(Column::new().child(Button::new("Copy")));
  let before = tree.accessibility_tree();
  tree.window().announce("Copied", super::Live::Polite);
  tree.pass_headless(&mut app);
  let first = tree.accessibility_tree();
  let said = |tree: &super::A11yTree| {
    tree
      .walk()
      .into_iter()
      .find(|node| node.name.as_deref() == Some("Copied"))
      .map(|node| (node.id, node.semantics.live))
  };
  let (first_id, live) = said(&first).expect("a status that says it");
  assert_eq!(live, Some(super::Live::Polite));
  assert!(before.update_to(&first).nodes.iter().any(|node| node.id == first_id));

  // The same words again are a status of their own: one that has just come, which a screen reader says again.
  tree.window().announce("Copied", super::Live::Polite);
  tree.pass_headless(&mut app);
  let second = tree.accessibility_tree();
  let (second_id, _) = said(&second).unwrap();
  assert_ne!(second_id, first_id);
  let update = first.update_to(&second);
  assert!(update.removed.contains(&first_id) && update.nodes.iter().any(|node| node.id == second_id));
}

struct Written(std::sync::Mutex<Vec<String>>);

impl crate::app::ClipboardWriter for Written {
  fn write_text(&self, text: &str) -> bool {
    self.0.lock().unwrap().push(text.to_owned());
    true
  }
}

/// A block of code built in a render, where it knows its window.
struct Snippet;

impl crate::app::component::Component for Snippet {
  type Props = ();

  fn create(_ctx: &mut crate::app::ctx::Ctx) -> Self {
    Self
  }

  fn render(&self, _ctx: &mut crate::app::ctx::Ctx) -> impl Into<crate::node::Element> {
    Column::new().child(crate::ui::CodeBlock::new("cargo run").language("sh"))
  }
}

#[test]
fn a_copied_code_block_says_so() {
  let mut tree = Tree::new();
  let mut app = App::new();
  tree.resize(400, 300);
  tree.mount_root::<Snippet>(&mut app, ());
  tree.pass_headless(&mut app);
  let written = Arc::new(Written(std::sync::Mutex::new(Vec::new())));
  tree.set_clipboard_writer(Some(written.clone()));
  let copy = id_of(&tree, Role::Button, "Copy code");
  assert!(tree.perform_accessibility_action(copy, A11yAction::Click));
  tree.pass_headless(&mut app);
  tree.pass_headless(&mut app);
  assert_eq!(*written.0.lock().unwrap(), ["cargo run"]);
  let semantic = tree.accessibility_tree();
  assert!(
    semantic
      .walk()
      .into_iter()
      .any(|node| node.role() == Some(Role::Status) && node.name.as_deref() == Some("Copied")),
    "{}",
    semantic.outline()
  );
}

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

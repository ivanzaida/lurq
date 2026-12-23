//! What a screen reader is told while the keys move through a list and the focus stays in what opened it: the element
//! with the focus names the item the keys are on, and what it controls, as elements of the semantic tree.

use lurq::{
  a11y::{A11yAction, A11yNode, A11yTree, Role},
  components::Column,
  core::Signal,
  ui::{Combobox, CommandItem, CommandPalette, Mention, Mentions, MentionsController, Select},
};

use super::stage::Stage;

fn focused(tree: &A11yTree) -> &A11yNode {
  let id = tree
    .focus
    .unwrap_or_else(|| panic!("nothing focused in\n{}", tree.outline()));
  tree.get(id).unwrap()
}

/// What the item the keys are on is called, where the element with the focus names one.
fn active(stage: &Stage) -> Option<String> {
  let tree = stage.tree.accessibility_tree();
  let item = tree
    .get(focused(&tree).active_descendant?)
    .expect("an element of the tree");
  assert_eq!(item.role(), Some(Role::Option));
  item.name.clone()
}

fn themes() -> Vec<(String, &'static str)> {
  // Two of one name: which of them the keys are on is not told by the name.
  vec![
    ("light".to_owned(), "Light"),
    ("dark".to_owned(), "Dark"),
    ("darker".to_owned(), "Dark"),
  ]
}

#[test]
fn an_open_select_names_the_option_the_keys_are_on_and_controls_its_list() {
  let value = Signal::new("light".to_owned());
  let mut stage = Stage::new(move |_| {
    Column::new()
      .size(400.0, 300.0)
      .child(Select::new(value.clone(), themes()).id("select"))
      .into()
  });
  stage.key("Tab");
  assert_eq!(active(&stage), None, "closed");
  stage.key("ArrowDown");
  assert_eq!(active(&stage).as_deref(), Some("Light"));
  let tree = stage.tree.accessibility_tree();
  let [list] = focused(&tree).controls[..] else {
    panic!("it controls its list:\n{}", tree.outline());
  };
  assert_eq!(tree.get(list).unwrap().role(), Some(Role::ListBox));
  stage.key("ArrowDown");
  let first = stage.tree.accessibility_tree();
  assert_eq!(active(&stage).as_deref(), Some("Dark"));
  stage.key("ArrowDown");
  assert_eq!(active(&stage).as_deref(), Some("Dark"));
  assert_ne!(
    focused(&first).active_descendant,
    focused(&stage.tree.accessibility_tree()).active_descendant,
    "the other of the two called Dark"
  );
  stage.key("Escape");
  assert_eq!(active(&stage), None);
  assert!(focused(&stage.tree.accessibility_tree()).controls.is_empty());
}

#[test]
fn a_comboboxs_input_names_the_option_the_keys_are_on() {
  let value = Signal::new("light".to_owned());
  let mut stage = Stage::new(move |_| {
    Column::new()
      .size(400.0, 300.0)
      .child(Combobox::new(value.clone(), themes()).id("theme"))
      .into()
  });
  stage.key("Tab");
  stage.key("ArrowDown");
  stage.key("ArrowDown");
  assert_eq!(active(&stage).as_deref(), Some("Dark"));
}

#[test]
fn a_palettes_input_names_the_command_the_keys_are_on() {
  let open = Signal::new(true);
  let mut stage = Stage::new(move |_| {
    Column::new()
      .size(400.0, 300.0)
      .child(
        CommandPalette::new(open.clone()).group("View", [CommandItem::new("Zoom in"), CommandItem::new("Zoom out")]),
      )
      .into()
  });
  stage.pass();
  assert_eq!(active(&stage).as_deref(), Some("Zoom in"));
  stage.key("ArrowDown");
  assert_eq!(active(&stage).as_deref(), Some("Zoom out"));
}

#[test]
fn a_mentions_field_names_the_offer_the_keys_are_on() {
  let (text, controller) = (Signal::new(String::new()), MentionsController::new());
  let mut stage = Stage::new(move |_| {
    Column::new()
      .size(400.0, 300.0)
      .child(
        Mentions::new(text.clone(), &controller)
          .trigger('@', vec![Mention::new("Ivan Zaida"), Mention::new("Ivy Chen")])
          .id("comment"),
      )
      .into()
  });
  stage.key("Tab");
  assert_eq!(active(&stage), None);
  stage.key("@");
  stage.pass();
  assert_eq!(active(&stage).as_deref(), Some("Ivan Zaida"));
  stage.key("ArrowDown");
  assert_eq!(active(&stage).as_deref(), Some("Ivy Chen"));
}

#[test]
fn a_select_says_what_is_chosen_and_a_comboboxs_input_is_the_combobox() {
  let (value, typed) = (Signal::new("dark".to_owned()), Signal::new("light".to_owned()));
  let mut stage = Stage::new(move |_| {
    Column::new()
      .size(400.0, 300.0)
      .child(Select::new(value.clone(), themes()).label("Theme").id("select"))
      .child(Combobox::new(typed.clone(), themes()).label("Mode").id("mode"))
      .into()
  });
  stage.key("Tab");
  let tree = stage.tree.accessibility_tree();
  let select = focused(&tree);
  assert_eq!(
    (select.role(), select.name.as_deref()),
    (Some(Role::ComboBox), Some("Theme"))
  );
  assert_eq!(select.semantics.get_value(), Some("Dark"));
  stage.key("Tab");
  let tree = stage.tree.accessibility_tree();
  let input = focused(&tree);
  assert_eq!(
    (input.role(), input.name.as_deref()),
    (Some(Role::ComboBox), Some("Mode"))
  );
  assert_eq!(input.semantics.get_expanded(), Some(false));
  assert!(input.text.is_some(), "it is typed in");
  let boxes = tree
    .walk()
    .into_iter()
    .filter(|node| node.role() == Some(Role::ComboBox));
  assert_eq!(boxes.count(), 2, "each is one element:\n{}", tree.outline());
  let id = input.id;
  assert!(stage.tree.perform_accessibility_action(id, A11yAction::Expand));
  stage.pass();
  let tree = stage.tree.accessibility_tree();
  assert_eq!(tree.get(id).unwrap().semantics.get_expanded(), Some(true));
  assert_eq!(tree.get(id).unwrap().controls.len(), 1);
}

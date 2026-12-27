//! Backspace with the key held for words, in the controls that are built on a text input (#512).

use lurq::{
  components::Column,
  core::Signal,
  node::Element,
  ui::{Combobox, Input, NumberInput, SearchField, Textarea},
};

use super::stage::Stage;
use crate::support::word_key;

/// A page of the control alone, which has the focus.
fn focused(control: impl Fn() -> Element + Send + Sync + 'static) -> Stage {
  let mut stage = Stage::new(move |_| Column::new().size(400.0, 300.0).child(control()).into());
  stage.key("Tab");
  stage
}

fn delete_word(stage: &mut Stage) {
  stage.key("End");
  word_key(&mut stage.tree, "Backspace", false);
  stage.pass();
}

#[test]
fn an_input_a_textarea_and_a_search_field_delete_a_word() {
  let value = Signal::new(String::new());
  let (input, area, search) = (value.clone(), value.clone(), value.clone());
  let controls: [Box<dyn Fn() -> Element + Send + Sync>; 3] = [
    Box::new(move || Input::new(input.clone()).into()),
    Box::new(move || Textarea::new(area.clone()).into()),
    Box::new(move || SearchField::new(search.clone()).into()),
  ];
  for control in controls {
    value.set("one two".to_owned());
    let mut stage = focused(control);
    delete_word(&mut stage);
    assert_eq!(value.get(), "one ");
  }
}

#[test]
fn a_read_only_input_keeps_its_words() {
  let value = Signal::new("one two".to_owned());
  let bound = value.clone();
  let mut stage = focused(move || Input::new(bound.clone()).read_only(true).into());
  delete_word(&mut stage);
  assert_eq!(value.get(), "one two");
}

#[test]
fn a_combobox_deletes_a_word_of_what_is_typed() {
  let value = Signal::new(String::new());
  let mut stage = focused(move || {
    Combobox::new(value.clone(), vec![("ab".to_owned(), "a b"), ("c".to_owned(), "c")])
      .id("box")
      .into()
  });
  for key in ["a", " ", "b"] {
    stage.key(key);
  }
  delete_word(&mut stage);
  let typed = stage
    .tree
    .get_element_by_id_mut("box-input")
    .and_then(|element| element.as_text_input())
    .map(|input| input.value());
  assert_eq!(typed.as_deref(), Some("a "));
}

#[test]
fn a_number_field_deletes_its_number() {
  let value = Signal::new(120.0);
  let mut stage = focused(move || NumberInput::new(value.clone()).id("qty").into());
  delete_word(&mut stage);
  let typed = stage
    .tree
    .get_element_by_id_mut("qty")
    .and_then(|element| element.as_text_input())
    .map(|input| input.value());
  assert_eq!(typed.as_deref(), Some(""));
}

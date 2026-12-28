//! Backspace and Delete with the key held for words, Ctrl or Option on a Mac: what a word is, what stops the deletion,
//! what `on_input` and the undo have of it (#512).

use std::sync::{Arc, Mutex};

use lurq::{
  app::{Tree, events::TextInputEvent},
  components::{InputToken, InputTokenStyle, InputTokens, TextInput, TextInputController},
  core::Signal,
  node::color::Color,
};

use crate::support::{run_pass, shortcut, word_key};

struct Field {
  tree: Tree,
  value: Signal<String>,
  controller: TextInputController,
  /// What `on_input` was told the value would be, in order.
  told: Arc<Mutex<Vec<String>>>,
}

impl Field {
  /// A focused input of several lines that holds `text`, the caret at its end.
  fn new(text: &str) -> Self {
    Self::with(text, |input| input)
  }

  fn with(text: &str, dress: impl FnOnce(TextInput) -> TextInput) -> Self {
    let value = Signal::new(text.to_owned());
    let controller = TextInputController::new();
    let told = Arc::new(Mutex::new(Vec::new()));
    let log = told.clone();
    let input = TextInput::new(value.clone())
      .id("field")
      .controller(controller.clone())
      .on_input(move |event: TextInputEvent| log.lock().unwrap().push(event.new_value.clone()))
      .multiline();
    let mut tree = Tree::new();
    tree.set_root(dress(input));
    run_pass(&mut tree);
    tree.get_element_by_id_mut("field").unwrap().focus();
    let mut field = Self {
      tree,
      value,
      controller,
      told,
    };
    field.plain("End");
    field
  }

  fn select(&mut self, anchor: usize, caret: usize) {
    self.controller.select(anchor, caret).unwrap();
  }

  fn selection(&self) -> std::ops::Range<usize> {
    self.controller.selection().unwrap().range()
  }

  fn word(&mut self, key: &str) -> String {
    word_key(&mut self.tree, key, false);
    run_pass(&mut self.tree);
    self.value.get()
  }

  fn plain(&mut self, key: &str) -> String {
    self.tree.key_down(key.into(), key.into(), false, false, false);
    run_pass(&mut self.tree);
    self.value.get()
  }

  fn undo(&mut self) -> String {
    shortcut(&mut self.tree, "z", "KeyZ", false);
    self.value.get()
  }

  fn told(&self) -> Vec<String> {
    self.told.lock().unwrap().clone()
  }
}

#[test]
fn a_word_goes_back_from_the_caret_and_on_from_it() {
  let mut field = Field::new("one two three");
  assert_eq!(field.word("Backspace"), "one two ");
  assert_eq!(field.word("Backspace"), "one ");
  assert_eq!(field.selection(), 4..4);
  field.select(0, 0);
  assert_eq!(field.word("Delete"), "");

  let mut field = Field::new("one two three");
  field.select(5, 5);
  assert_eq!(field.word("Delete"), "one tthree", "on to where Ctrl+Right goes");
  assert_eq!(field.word("Backspace"), "one three");
}

#[test]
fn only_the_selection_goes_where_there_is_one() {
  for key in ["Backspace", "Delete"] {
    let mut field = Field::new("one two three");
    field.select(5, 6);
    assert_eq!(field.word(key), "one to three");
  }
}

#[test]
fn nothing_is_told_of_at_the_ends_of_the_text() {
  let mut field = Field::new("word");
  assert_eq!(field.word("Delete"), "word");
  field.select(0, 0);
  assert_eq!(field.word("Backspace"), "word");
  assert!(field.told().is_empty());
  assert_eq!(field.undo(), "word", "no step of the undo either");
}

#[test]
fn the_handler_hears_it_once_with_the_value_after_it_and_can_refuse_it() {
  let mut field = Field::new("one two");
  field.word("Backspace");
  assert_eq!(field.told(), ["one "]);

  let mut refused = Field::with("one two", |input| {
    input.on_input(|event: TextInputEvent| event.prevent_default())
  });
  assert_eq!(refused.word("Backspace"), "one two");
  refused.select(0, 0);
  assert_eq!(refused.word("Delete"), "one two");
  assert_eq!(refused.undo(), "one two");
}

#[test]
fn one_undo_brings_one_word_back() {
  let mut field = Field::new("one ");
  for key in ["t", "w", "o"] {
    field.plain(key);
  }
  assert_eq!(field.word("Backspace"), "one ");
  assert_eq!(field.word("Backspace"), "");
  assert_eq!(field.undo(), "one ");
  assert_eq!(field.undo(), "one two", "not joined with the letters typed before");
  assert_eq!(field.undo(), "one ");
}

#[test]
fn shift_held_beside_it_changes_nothing() {
  let mut field = Field::new("one two three");
  word_key(&mut field.tree, "Backspace", true);
  assert_eq!(field.value.get(), "one two ");
}

#[test]
fn a_masked_value_goes_whole_on_that_side() {
  let mut field = Field::with("two words here", |input| input.mask());
  field.plain("Home");
  for _ in 0..6 {
    field.plain("ArrowRight");
  }
  assert_eq!(field.word("Delete"), "two wo");
  field.plain("ArrowLeft");
  assert_eq!(field.word("Backspace"), "o");
}

#[test]
fn an_atomic_token_stops_it_and_is_selected_first() {
  // "ab [wgpu gl] cd": the token has a space in it, where a word would end.
  let source = "ab wgpu gl cd";
  let token = 3..10;
  let look = InputTokenStyle::new(Color::new(1, 2, 3, 255), Color::new(4, 5, 6, 255));
  let field = |caret: usize| {
    let tokens = InputTokens::new(source, vec![InputToken::new(token.clone(), look.clone()).atomic(true)]).unwrap();
    let mut field = Field::with(source, |input| input.tokens(tokens));
    field.select(caret, caret);
    field
  };

  let mut after = field(token.end);
  assert_eq!(after.word("Backspace"), source, "selected, not deleted");
  assert_eq!(after.selection(), token);
  assert_eq!(after.word("Backspace"), "ab  cd");

  let mut before = field(token.start);
  assert_eq!(before.word("Delete"), source);
  assert_eq!(before.selection(), token);

  // From the space beside it, the space alone goes.
  assert_eq!(field(token.end + 1).word("Backspace"), "ab wgpu glcd");
  assert_eq!(field(token.start - 1).word("Delete"), "abwgpu gl cd");
}

#[test]
fn shift_with_delete_alone_deletes_no_word() {
  let mut field = Field::new("one two");
  field.select(0, 0);
  field
    .tree
    .key_down("Delete".into(), "Delete".into(), true, false, false);
  assert_eq!(field.value.get(), "one two", "a cut of no selection");
}

#[cfg(not(target_vendor = "apple"))]
#[test]
fn meta_with_backspace_is_a_plain_one_where_there_is_no_command_key() {
  let mut field = Field::new("one two");
  field
    .tree
    .key_down_with_meta("Backspace".into(), "Backspace".into(), false, false, false, true);
  assert_eq!(field.value.get(), "one tw");
}

#[cfg(target_vendor = "apple")]
#[test]
fn command_with_backspace_deletes_to_the_start_of_the_line() {
  let mut field = Field::new("one\ntwo three");
  shortcut(&mut field.tree, "Backspace", "Backspace", false);
  assert_eq!(field.value.get(), "one\n");
}

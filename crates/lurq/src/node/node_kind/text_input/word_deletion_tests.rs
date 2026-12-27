//! Where a deletion of a word ends is where the caret's move by a word does, and where one to the start of the line
//! does, whose key only a Mac has.

use super::*;
use crate::core::NodeId;

fn key() -> KeyboardEvent {
  KeyboardEvent::new("Backspace", "", false, false, false, false, NodeId::UNASSIGNED)
}

fn input(text: &str, caret: usize) -> TextInputState {
  let state = TextInputState::new(Signal::new(text.to_owned()));
  state.inner.lock().caret = caret;
  state
}

fn to_line_start(text: &str, caret: usize) -> String {
  let state = input(text, caret);
  state.delete_to_line_start(&key());
  state.value()
}

#[test]
fn a_word_ends_where_the_arrows_end_it_in_any_script() {
  for text in [
    "one two  three",
    "Привіт, світе мій",
    "שלום עולם טוב",
    "漢字 かな",
    "a 👨‍👩‍👧‍👦👍🏽 b",
    "cafe\u{301} noir",
    "one\r\ntwo\n\nthree",
  ] {
    for (caret, _) in text.char_indices().chain([(text.len(), ' ')]) {
      let (moved, deleted) = (input(text, caret), input(text, caret));
      moved.move_word_left(false);
      let start = moved.inner.lock().caret;
      assert_eq!(deleted.delete_word(true, &key()), start < caret, "{text:?} at {caret}");
      assert_eq!(deleted.value(), format!("{}{}", &text[..start], &text[caret..]));
      assert_eq!(deleted.inner.lock().caret, start);

      let (moved, deleted) = (input(text, caret), input(text, caret));
      moved.move_word_right(false);
      let end = moved.inner.lock().caret;
      assert_eq!(deleted.delete_word(false, &key()), end > caret, "{text:?} at {caret}");
      assert_eq!(deleted.value(), format!("{}{}", &text[..caret], &text[end..]));
      assert_eq!(deleted.inner.lock().caret, caret);
    }
  }
}

#[test]
fn a_line_goes_back_to_its_start_and_there_its_break_does() {
  assert_eq!(to_line_start("one\ntwo three", 8), "one\nthree");
  assert_eq!(to_line_start("one two", 7), "");
  assert_eq!(to_line_start("one\ntwo", 4), "onetwo");
  assert_eq!(to_line_start("one\ntwo", 0), "one\ntwo");
}

//! What the tree is told a key is, where keys are typed one after another for one letter: a dead key (`^` of a French
//! keyboard) writes nothing and waits for the next, which brings the letter of both (`ê`), or the accent and its own
//! letter where the two make none (`^t`).

use unicode_segmentation::UnicodeSegmentation;
use winit::{
  event::KeyEvent,
  keyboard::{Key, NamedKey},
};

use super::named_key_to_string;

/// The DOM's name for a key that waits for the next one.
const DEAD: &str = "Dead";

/// What a press writes, and `None` for a release.
pub(super) fn written_by(event: &KeyEvent) -> Option<&str> {
  let text = event.text.as_deref();
  // winit for macOS makes the text of a space from its name: the accent that waited is in what the system wrote.
  #[cfg(target_os = "macos")]
  if text == Some(" ") {
    use winit::platform::modifier_supplement::KeyEventExtModifierSupplement;
    return event
      .text_with_all_modifiers()
      .filter(|written| !written.trim().is_empty())
      .or(text);
  }
  text
}

/// The name of a press or a release, and what a press types before it: each is a press of its own, for a press types
/// one letter.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct TypedKey {
  pub before: Vec<String>,
  pub key: String,
}

impl TypedKey {
  /// `text` is what the press writes, `None` for a release. With Ctrl or Cmd held, `is_command`, a key writes nothing
  /// and waits for none.
  pub(super) fn of(logical: &Key, text: Option<&str>, is_command: bool) -> Self {
    let alone = |key: String| Self {
      before: Vec::new(),
      key,
    };
    if is_command {
      return alone(match logical {
        Key::Dead(accent) => accent.map_or_else(|| DEAD.to_owned(), String::from),
        Key::Named(named) => named_key_to_string(*named).to_owned(),
        Key::Character(letter) => text.unwrap_or(letter).to_owned(),
        Key::Unidentified(_) => text.unwrap_or_default().to_owned(),
      });
    }
    let mut written: Vec<String> = text
      .unwrap_or_default()
      .graphemes(true)
      .filter(|letter| !letter.chars().any(writes_nothing))
      .map(str::to_owned)
      .collect();
    let named = match logical {
      // A space of another width, as Shift gives on some keyboards, is the key of every space.
      Key::Named(NamedKey::Space) => written.pop().filter(|letter| !letter.trim().is_empty()),
      Key::Character(_) | Key::Dead(_) | Key::Unidentified(_) => written.pop(),
      Key::Named(_) => None,
    };
    let key = named.unwrap_or_else(|| match logical {
      Key::Dead(_) => DEAD.to_owned(),
      Key::Named(named) => named_key_to_string(*named).to_owned(),
      Key::Character(letter) => letter.to_string(),
      Key::Unidentified(_) => text.unwrap_or_default().to_owned(),
    });
    Self { before: written, key }
  }
}

/// The return of Enter, and the letters of no meaning macOS has for its arrows and function keys.
fn writes_nothing(letter: char) -> bool {
  letter.is_control() || ('\u{e000}'..='\u{f8ff}').contains(&letter)
}

#[cfg(test)]
mod tests {
  use winit::keyboard::SmolStr;

  use super::*;

  fn pressed(logical: Key, text: Option<&str>) -> Vec<String> {
    let TypedKey { mut before, key } = TypedKey::of(&logical, text, false);
    before.push(key);
    before
  }

  fn letter(letter: &str) -> Key {
    Key::Character(SmolStr::new(letter))
  }

  #[test]
  fn a_key_that_waits_for_the_next_is_dead_and_the_next_brings_the_letter() {
    assert_eq!(pressed(Key::Dead(Some('^')), None), ["Dead"]);
    assert_eq!(pressed(Key::Dead(None), None), ["Dead"]);
    assert_eq!(pressed(letter("ê"), Some("ê")), ["ê"]);
  }

  #[test]
  fn an_accent_that_makes_no_letter_with_the_next_key_is_typed_before_it() {
    assert_eq!(pressed(letter("t"), Some("^t")), ["^", "t"]);
    assert_eq!(pressed(Key::Dead(Some('^')), Some("^^")), ["^", "^"]);
    assert_eq!(pressed(Key::Named(NamedKey::Space), Some("^")), ["^"]);
    assert_eq!(pressed(Key::Named(NamedKey::Enter), Some("^\r")), ["^", "Enter"]);
    assert_eq!(
      pressed(Key::Named(NamedKey::Backspace), Some("^\u{8}")),
      ["^", "Backspace"]
    );
  }

  #[test]
  fn every_other_key_has_the_name_it_had() {
    assert_eq!(pressed(letter("a"), Some("a")), ["a"]);
    // A release has no text.
    assert_eq!(pressed(letter("a"), None), ["a"]);
    assert_eq!(pressed(Key::Named(NamedKey::Space), Some(" ")), [" "]);
    assert_eq!(pressed(Key::Named(NamedKey::Space), Some("\u{202f}")), [" "]);
    assert_eq!(pressed(Key::Named(NamedKey::Space), None), [" "]);
    assert_eq!(pressed(Key::Named(NamedKey::Enter), Some("\r")), ["Enter"]);
    assert_eq!(pressed(Key::Named(NamedKey::Escape), Some("\u{1b}")), ["Escape"]);
    assert_eq!(pressed(Key::Named(NamedKey::ArrowUp), Some("\u{f700}")), ["ArrowUp"]);
    // One letter of two characters.
    assert_eq!(pressed(letter("e\u{302}"), Some("e\u{302}")), ["e\u{302}"]);
  }

  #[test]
  fn a_shortcut_waits_for_no_other_key() {
    let held = |logical: Key, text| TypedKey::of(&logical, text, true);
    let alone = |key: &str| TypedKey {
      before: Vec::new(),
      key: key.to_owned(),
    };
    assert_eq!(held(Key::Dead(Some('`')), None), alone("`"));
    assert_eq!(held(letter("c"), Some("c")), alone("c"));
    assert_eq!(held(Key::Named(NamedKey::Space), Some(" ")), alone(" "));
  }
}

//! Whose a key of a keyboard attached to a phone is: the tree's, or the text system's, which types it into the
//! focused input as the screen's keyboard does.

use std::collections::HashSet;

use crate::{
  app::events::{EditCommand, KeyboardEvent},
  core::NodeId,
};

/// A key of a keyboard attached to the device, pressed or let go.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct HardwareKey {
  pub(super) key: String,
  pub(super) code: String,
  pub(super) shift: bool,
  pub(super) ctrl: bool,
  pub(super) alt: bool,
  pub(super) meta: bool,
  pub(super) down: bool,
}

/// What the text system has to type into as a key goes down.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Typing {
  /// No text input is typed into: every key is the tree's.
  Nothing,
  Input,
  /// An input with text being composed in it: the arrows choose a candidate, and Enter confirms it.
  Composing,
}

impl Typing {
  /// Whether a key that goes down is the tree's. The text system has what types and what edits; the tree has the
  /// keys that leave the input, those that choose from a list under it, and the shortcuts of the app.
  pub(super) fn leaves_to_tree(self, key: &HardwareKey) -> bool {
    let leaves_input = matches!(key.key.as_str(), "Tab" | "Escape");
    match self {
      Self::Nothing => true,
      Self::Composing => leaves_input,
      Self::Input => {
        leaves_input
          || match key.key.as_str() {
            "ArrowUp" | "ArrowDown" => !(key.ctrl || key.alt || key.meta),
            // The text system does nothing with these.
            "Home" | "End" | "PageUp" | "PageDown" => true,
            // The text system says a line break, and nothing of what was held with it.
            "Enter" => key.shift || key.ctrl || key.alt || key.meta,
            // A word or a line deleted: the tree knows both.
            "Backspace" | "Delete" => key.alt || key.meta,
            "ArrowLeft" | "ArrowRight" => false,
            _ => key.meta && !edits(key),
          }
      }
    }
  }
}

/// Whether the key is a command of editing the text system runs. It does nothing with those of undo and redo.
fn edits(key: &HardwareKey) -> bool {
  let event = KeyboardEvent::new(
    key.key.as_str(),
    key.code.as_str(),
    key.shift,
    key.ctrl,
    key.alt,
    key.meta,
    NodeId::UNASSIGNED,
  );
  matches!(
    EditCommand::of_key_on(&event, true),
    Some(EditCommand::Cut | EditCommand::Copy | EditCommand::Paste | EditCommand::SelectAll)
  )
}

/// The keys that are down and went to the tree, by their HID usage. A key's release goes where its press went,
/// though the press gave the focus to an input or took it from one.
#[derive(Default)]
pub(super) struct TreeKeys(HashSet<isize>);

impl TreeKeys {
  /// A key went down, for the tree or not.
  pub(super) fn pressed(&mut self, usage: isize, for_tree: bool) {
    if for_tree {
      self.0.insert(usage);
    } else {
      self.0.remove(&usage);
    }
  }

  /// A key was let go. Tells whether that is the tree's to know, once for a press.
  pub(super) fn released(&mut self, usage: isize) -> bool {
    self.0.remove(&usage)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn key(name: &str) -> HardwareKey {
    let code = match name.as_bytes() {
      [letter] if letter.is_ascii_alphabetic() => format!("Key{}", name.to_ascii_uppercase()),
      _ => name.to_owned(),
    };
    HardwareKey {
      key: name.to_owned(),
      code,
      down: true,
      ..HardwareKey::default()
    }
  }

  fn shift(key: HardwareKey) -> HardwareKey {
    HardwareKey { shift: true, ..key }
  }

  fn alt(key: HardwareKey) -> HardwareKey {
    HardwareKey { alt: true, ..key }
  }

  fn meta(key: HardwareKey) -> HardwareKey {
    HardwareKey { meta: true, ..key }
  }

  #[test]
  fn what_types_is_the_text_systems() {
    for key in [
      key("a"),
      shift(key("a")),
      shift(key(";")),
      alt(key("a")),
      key("1"),
      key(" "),
      key("Enter"),
      key("Backspace"),
      key("Delete"),
      key("і"),
    ] {
      assert!(!Typing::Input.leaves_to_tree(&key), "{key:?}");
      assert!(!Typing::Composing.leaves_to_tree(&key), "{key:?}");
      assert!(Typing::Nothing.leaves_to_tree(&key), "{key:?}");
    }
  }

  #[test]
  fn tab_and_escape_leave_an_input() {
    for key in [key("Tab"), shift(key("Tab")), key("Escape")] {
      assert!(Typing::Input.leaves_to_tree(&key), "{key:?}");
      assert!(Typing::Composing.leaves_to_tree(&key), "{key:?}");
    }
  }

  #[test]
  fn up_and_down_choose_from_a_list_and_the_other_arrows_move_the_caret() {
    assert!(Typing::Input.leaves_to_tree(&key("ArrowUp")));
    assert!(Typing::Input.leaves_to_tree(&shift(key("ArrowDown"))));
    for key in [
      key("ArrowLeft"),
      key("ArrowRight"),
      meta(key("ArrowUp")),
      alt(key("ArrowDown")),
      meta(key("ArrowLeft")),
    ] {
      assert!(!Typing::Input.leaves_to_tree(&key), "{key:?}");
    }
  }

  #[test]
  fn what_the_text_system_does_nothing_with_is_the_trees() {
    for key in [
      key("Home"),
      key("End"),
      shift(key("Home")),
      key("PageUp"),
      key("PageDown"),
    ] {
      assert!(Typing::Input.leaves_to_tree(&key), "{key:?}");
    }
  }

  #[test]
  fn a_word_or_a_line_is_deleted_by_the_tree() {
    for key in [alt(key("Backspace")), meta(key("Backspace")), alt(key("Delete"))] {
      assert!(Typing::Input.leaves_to_tree(&key), "{key:?}");
      assert!(!Typing::Composing.leaves_to_tree(&key), "{key:?}");
    }
    assert!(!Typing::Input.leaves_to_tree(&shift(key("Backspace"))));
  }

  #[test]
  fn enter_with_a_modifier_is_the_trees() {
    assert!(Typing::Input.leaves_to_tree(&shift(key("Enter"))));
    assert!(Typing::Input.leaves_to_tree(&meta(key("Enter"))));
  }

  #[test]
  fn command_is_the_apps_but_where_the_text_system_edits() {
    for key in [
      meta(key("k")),
      meta(key("b")),
      shift(meta(key("a"))),
      meta(key("z")),
      shift(meta(key("z"))),
      // Z's place on a Ukrainian keyboard.
      meta(HardwareKey {
        code: "KeyZ".to_owned(),
        ..key("я")
      }),
    ] {
      assert!(Typing::Input.leaves_to_tree(&key), "{key:?}");
    }
    for key in [
      meta(key("a")),
      meta(key("c")),
      meta(key("v")),
      meta(key("x")),
      // C's place on a Ukrainian keyboard.
      meta(HardwareKey {
        code: "KeyC".to_owned(),
        ..key("с")
      }),
    ] {
      assert!(!Typing::Input.leaves_to_tree(&key), "{key:?}");
    }
  }

  #[test]
  fn a_composition_has_the_arrows_and_enter() {
    for key in [key("ArrowUp"), key("ArrowDown"), shift(key("Enter")), meta(key("k"))] {
      assert!(!Typing::Composing.leaves_to_tree(&key), "{key:?}");
    }
  }

  #[test]
  fn a_release_goes_where_its_press_went() {
    const ENTER: isize = 0x28;
    const SLASH: isize = 0x38;
    let mut keys = TreeKeys::default();
    // A shortcut gives an input the focus: its release is the tree's all the same, and once.
    keys.pressed(SLASH, true);
    assert!(keys.released(SLASH));
    assert!(!keys.released(SLASH));
    // Enter typed into an input that it closes.
    keys.pressed(ENTER, false);
    assert!(!keys.released(ENTER));
    // A release that never came is not left for the key's next press.
    keys.pressed(ENTER, true);
    keys.pressed(ENTER, false);
    assert!(!keys.released(ENTER));
  }
}

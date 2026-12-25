//! Which of the keys that are down went down in this window. A key pressed in another program, or in another window
//! of the app, and still held as this one gets the focus presses nothing here: neither the press winit makes up for
//! it (Windows, X11) nor the repeats the system goes on with (everywhere), until it is let go and pressed again.

use std::collections::HashMap;

use winit::{event::ElementState, keyboard::PhysicalKey};

/// X11's first repeat of a key held since before the focus is not marked as one; Windows marks it, so that there a
/// press with no mark is a new one, whose release before went elsewhere.
const FIRST_REPEAT_IS_MARKED: bool = cfg!(windows);

#[derive(Clone, Copy, PartialEq, Eq)]
enum WentDown {
  Here,
  Elsewhere,
}

/// What a key event is for the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum KeyInput {
  Press,
  Repeat,
  Release,
}

#[derive(Default)]
pub(super) struct HeldKeys {
  down: HashMap<PhysicalKey, WentDown>,
  /// The window has the focus and no key event since it came: a repeat now is of a key held on the way.
  arriving: bool,
}

impl HeldKeys {
  /// What the event is, or `None` where the window is told nothing of it.
  pub(super) fn input(
    &mut self,
    key: PhysicalKey,
    state: ElementState,
    repeat: bool,
    synthetic: bool,
  ) -> Option<KeyInput> {
    if state == ElementState::Released {
      self.arriving = false;
      self.down.remove(&key);
      return Some(KeyInput::Release);
    }
    if synthetic {
      self.down.insert(key, WentDown::Elsewhere);
      return None;
    }
    let held = self.down.get(&key).copied();
    let from_elsewhere = match held {
      Some(WentDown::Elsewhere) => repeat || !FIRST_REPEAT_IS_MARKED,
      Some(WentDown::Here) => false,
      None => repeat && self.arriving,
    };
    if from_elsewhere {
      self.down.insert(key, WentDown::Elsewhere);
      return None;
    }
    self.arriving = false;
    self.down.insert(key, WentDown::Here);
    Some(if repeat { KeyInput::Repeat } else { KeyInput::Press })
  }

  pub(super) fn focus_changed(&mut self, focused: bool) {
    self.arriving = focused;
    if !focused {
      self.down.clear();
    }
  }

  /// An input method took a key here, whose repeats may come to the window once it has done with them.
  pub(super) fn composed(&mut self) {
    self.arriving = false;
  }
}

#[cfg(test)]
mod tests {
  use winit::keyboard::KeyCode;

  use super::*;

  const ENTER: PhysicalKey = PhysicalKey::Code(KeyCode::Enter);
  const TAB: PhysicalKey = PhysicalKey::Code(KeyCode::Tab);

  fn press(keys: &mut HeldKeys, key: PhysicalKey, repeat: bool) -> Option<KeyInput> {
    keys.input(key, ElementState::Pressed, repeat, false)
  }

  fn release(keys: &mut HeldKeys, key: PhysicalKey) -> Option<KeyInput> {
    keys.input(key, ElementState::Released, false, false)
  }

  #[test]
  fn a_key_held_as_the_window_gets_the_focus_presses_nothing_until_it_is_let_go() {
    let mut keys = HeldKeys::default();
    // Windows and X11 make a press up for it, before the focus is told of.
    assert_eq!(keys.input(ENTER, ElementState::Pressed, false, true), None);
    keys.focus_changed(true);
    for _ in 0..3 {
      assert_eq!(press(&mut keys, ENTER, true), None);
    }
    // Another key is none of it.
    assert_eq!(press(&mut keys, TAB, false), Some(KeyInput::Press));
    assert_eq!(press(&mut keys, ENTER, true), None);
    assert_eq!(release(&mut keys, ENTER), Some(KeyInput::Release));
    assert_eq!(press(&mut keys, ENTER, false), Some(KeyInput::Press));
  }

  #[test]
  fn repeats_alone_tell_a_held_key_where_no_press_is_made_up_for_it() {
    let mut keys = HeldKeys::default();
    keys.focus_changed(true);
    assert_eq!(press(&mut keys, ENTER, true), None);
    assert_eq!(press(&mut keys, ENTER, true), None);
    assert_eq!(release(&mut keys, ENTER), Some(KeyInput::Release));
    assert_eq!(press(&mut keys, ENTER, false), Some(KeyInput::Press));
  }

  #[test]
  fn a_key_pressed_here_repeats() {
    let mut keys = HeldKeys::default();
    keys.focus_changed(true);
    assert_eq!(press(&mut keys, ENTER, false), Some(KeyInput::Press));
    assert_eq!(press(&mut keys, ENTER, true), Some(KeyInput::Repeat));
    // The focus leaves with the key down and comes back: it is held from elsewhere now.
    keys.focus_changed(false);
    keys.focus_changed(true);
    assert_eq!(press(&mut keys, ENTER, true), None);
  }

  #[test]
  fn repeats_an_input_method_passes_on_are_told() {
    let mut keys = HeldKeys::default();
    keys.focus_changed(true);
    keys.composed();
    assert_eq!(press(&mut keys, ENTER, true), Some(KeyInput::Repeat));
  }

  #[cfg(windows)]
  #[test]
  fn a_new_press_counts_though_the_release_before_it_never_came() {
    let mut keys = HeldKeys::default();
    assert_eq!(keys.input(ENTER, ElementState::Pressed, false, true), None);
    keys.focus_changed(true);
    assert_eq!(press(&mut keys, ENTER, false), Some(KeyInput::Press));
  }

  #[cfg(not(windows))]
  #[test]
  fn a_first_repeat_with_no_mark_presses_nothing() {
    let mut keys = HeldKeys::default();
    assert_eq!(keys.input(ENTER, ElementState::Pressed, false, true), None);
    keys.focus_changed(true);
    assert_eq!(press(&mut keys, ENTER, false), None);
    assert_eq!(press(&mut keys, ENTER, true), None);
  }
}

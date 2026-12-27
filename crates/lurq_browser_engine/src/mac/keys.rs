//! A key as macOS tells of it.

use objc2::rc::Retained;
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_foundation::{NSPoint, NSProcessInfo, NSString};

use super::hosted::Hosted;
use crate::input::{Key, Modifiers};

/// The key's number, by its place: `kVK_*` of Carbon.
fn number(code: &str) -> u16 {
  match code {
    "KeyA" => 0x00,
    "KeyS" => 0x01,
    "KeyD" => 0x02,
    "KeyF" => 0x03,
    "KeyH" => 0x04,
    "KeyG" => 0x05,
    "KeyZ" => 0x06,
    "KeyX" => 0x07,
    "KeyC" => 0x08,
    "KeyV" => 0x09,
    "IntlBackslash" => 0x0A,
    "KeyB" => 0x0B,
    "KeyQ" => 0x0C,
    "KeyW" => 0x0D,
    "KeyE" => 0x0E,
    "KeyR" => 0x0F,
    "KeyY" => 0x10,
    "KeyT" => 0x11,
    "Digit1" => 0x12,
    "Digit2" => 0x13,
    "Digit3" => 0x14,
    "Digit4" => 0x15,
    "Digit6" => 0x16,
    "Digit5" => 0x17,
    "Equal" => 0x18,
    "Digit9" => 0x19,
    "Digit7" => 0x1A,
    "Minus" => 0x1B,
    "Digit8" => 0x1C,
    "Digit0" => 0x1D,
    "BracketRight" => 0x1E,
    "KeyO" => 0x1F,
    "KeyU" => 0x20,
    "BracketLeft" => 0x21,
    "KeyI" => 0x22,
    "KeyP" => 0x23,
    "Enter" => 0x24,
    "KeyL" => 0x25,
    "KeyJ" => 0x26,
    "Quote" => 0x27,
    "KeyK" => 0x28,
    "Semicolon" => 0x29,
    "Backslash" => 0x2A,
    "Comma" => 0x2B,
    "Slash" => 0x2C,
    "KeyN" => 0x2D,
    "KeyM" => 0x2E,
    "Period" => 0x2F,
    "Tab" => 0x30,
    "Space" => 0x31,
    "Backquote" => 0x32,
    "Backspace" => 0x33,
    "Escape" => 0x35,
    "MetaRight" => 0x36,
    "MetaLeft" => 0x37,
    "ShiftLeft" => 0x38,
    "CapsLock" => 0x39,
    "AltLeft" => 0x3A,
    "ControlLeft" => 0x3B,
    "ShiftRight" => 0x3C,
    "AltRight" => 0x3D,
    "ControlRight" => 0x3E,
    "F17" => 0x40,
    "NumpadDecimal" => 0x41,
    "NumpadMultiply" => 0x43,
    "NumpadAdd" => 0x45,
    "NumpadDivide" => 0x4B,
    "NumpadEnter" => 0x4C,
    "NumpadSubtract" => 0x4E,
    "F18" => 0x4F,
    "F19" => 0x50,
    "NumpadEqual" => 0x51,
    "Numpad0" => 0x52,
    "Numpad1" => 0x53,
    "Numpad2" => 0x54,
    "Numpad3" => 0x55,
    "Numpad4" => 0x56,
    "Numpad5" => 0x57,
    "Numpad6" => 0x58,
    "Numpad7" => 0x59,
    "F20" => 0x5A,
    "Numpad8" => 0x5B,
    "Numpad9" => 0x5C,
    "F5" => 0x60,
    "F6" => 0x61,
    "F7" => 0x62,
    "F3" => 0x63,
    "F8" => 0x64,
    "F9" => 0x65,
    "F11" => 0x67,
    "F13" => 0x69,
    "F16" => 0x6A,
    "F14" => 0x6B,
    "F10" => 0x6D,
    "F12" => 0x6F,
    "F15" => 0x71,
    "Insert" => 0x72,
    "Home" => 0x73,
    "PageUp" => 0x74,
    "Delete" => 0x75,
    "F4" => 0x76,
    "End" => 0x77,
    "F2" => 0x78,
    "PageDown" => 0x79,
    "F1" => 0x7A,
    "ArrowLeft" => 0x7B,
    "ArrowRight" => 0x7C,
    "ArrowDown" => 0x7D,
    "ArrowUp" => 0x7E,
    _ => 0xFFFF,
  }
}

/// What a key that has a name writes: AppKit has letters of its own for those that write none.
fn letters(key: &str, shift: bool) -> Option<char> {
  Some(match key {
    "Enter" => '\r',
    "Tab" if shift => '\u{19}',
    "Tab" => '\t',
    "Space" => ' ',
    "Backspace" => '\u{7f}',
    "Escape" => '\u{1b}',
    "ArrowUp" => '\u{f700}',
    "ArrowDown" => '\u{f701}',
    "ArrowLeft" => '\u{f702}',
    "ArrowRight" => '\u{f703}',
    "Insert" => '\u{f727}',
    "Delete" => '\u{f728}',
    "Home" => '\u{f729}',
    "End" => '\u{f72b}',
    "PageUp" => '\u{f72c}',
    "PageDown" => '\u{f72d}',
    _ => {
      let number = key
        .strip_prefix('F')?
        .parse::<u32>()
        .ok()
        .filter(|number| (1..=35).contains(number))?;
      char::from_u32(0xf703 + number)?
    }
  })
}

/// As they are written with Ctrl held, and without.
fn characters(key: &Key) -> Option<(String, String)> {
  let plain = match key.key.chars().count() {
    1 => key.key.clone(),
    _ => letters(&key.key, key.modifiers.shift)?.to_string(),
  };
  let control = plain.chars().next().map(|letter| letter.to_ascii_uppercase());
  let written = match control.filter(|letter| key.modifiers.ctrl && ('@'..='_').contains(letter)) {
    Some(letter) => char::from(letter as u8 & 0x1f).to_string(),
    None => plain.clone(),
  };
  Some((written, plain))
}

pub(super) fn flags(of: Modifiers) -> NSEventModifierFlags {
  let mut flags = NSEventModifierFlags::empty();
  flags.set(NSEventModifierFlags::Shift, of.shift);
  flags.set(NSEventModifierFlags::Control, of.ctrl);
  flags.set(NSEventModifierFlags::Option, of.alt);
  flags.set(NSEventModifierFlags::Command, of.meta);
  flags
}

pub(super) fn now() -> f64 {
  NSProcessInfo::processInfo().systemUptime()
}

/// Whether it is one that is held with others.
pub(super) fn is_held(key: &Key) -> bool {
  ["Shift", "Control", "Alt", "Meta", "CapsLock"].contains(&key.key.as_str())
}

impl Hosted {
  pub(super) fn key(&self, key: &Key) {
    let mut flags = flags(key.modifiers);
    if key.key.starts_with("Arrow") {
      flags |= NSEventModifierFlags::NumericPad | NSEventModifierFlags::Function;
    }
    let event = |kind, (written, plain): &(String, String)| -> Option<Retained<NSEvent>> {
      NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
        kind,
        NSPoint::ZERO,
        flags,
        now(),
        self.plan.stage().windowNumber(),
        None,
        &NSString::from_str(written),
        &NSString::from_str(plain),
        false,
        number(&key.code),
      )
    };
    if is_held(key) {
      if let Some(event) = event(NSEventType::FlagsChanged, &Default::default()) {
        self.view.flagsChanged(&event);
      }
      return;
    }
    let characters = characters(key).unwrap_or_default();
    match key.down {
      true => event(NSEventType::KeyDown, &characters).inspect(|event| self.view.keyDown(event)),
      false => event(NSEventType::KeyUp, &characters).inspect(|event| self.view.keyUp(event)),
    };
  }

  /// A letter pressed with Cmd that the page did nothing with, by the key's place: what the menus of an app do.
  pub(super) fn shortcut(&self, code: &str, shift: bool) {
    let edits = match (code, shift) {
      ("KeyA", false) => "selectAll",
      ("KeyZ", false) => "undo",
      ("KeyZ", true) => "redo",
      ("KeyX", false) => "cut",
      ("KeyC", false) => "copy",
      ("KeyV", false) => "paste",
      ("KeyV", true) => "pasteAndMatchStyle",
      ("KeyB", false) => return self.writes("bold"),
      ("KeyI", false) => return self.writes("italic"),
      ("KeyU", false) => return self.writes("underline"),
      _ => return,
    };
    self.edits(edits);
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_key_writes_what_the_mac_would() {
    let key = |key: &str, modifiers| {
      characters(&Key {
        key: key.into(),
        code: String::new(),
        down: true,
        modifiers,
      })
    };
    let [none, ctrl, shift] = [(false, false), (true, false), (false, true)].map(|(ctrl, shift)| Modifiers {
      ctrl,
      shift,
      ..Default::default()
    });
    let same = |text: &str| Some((text.to_owned(), text.to_owned()));
    assert_eq!((key("я", none), key("Enter", none)), (same("я"), same("\r")));
    assert_eq!((key("F5", none), key("F1", none)), (same("\u{f708}"), same("\u{f704}")));
    assert_eq!(key("c", ctrl), Some(("\u{3}".into(), "c".into())));
    assert_eq!((key("Tab", shift), key("Dead", none)), (same("\u{19}"), None));
  }
}

use std::path::PathBuf;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
  pub shift: bool,
  pub ctrl: bool,
  pub alt: bool,
  pub meta: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
  Left,
  Right,
  Middle,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mouse {
  Move,
  Leave,
  Down {
    button: Button,
    double: bool,
  },
  Up {
    button: Button,
  },
  /// 120 a notch; up and right are positive.
  Wheel {
    x: i32,
    y: i32,
  },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
  pub key: String,
  pub code: String,
  pub down: bool,
  pub modifiers: Modifiers,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Finger {
  Down,
  Move,
  Up,
  Cancel,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dragged {
  Enter(Vec<PathBuf>),
  Over,
  Leave,
  Drop,
}

/// Points are in physical pixels of the page.
#[derive(Clone, Debug, PartialEq)]
pub enum Input {
  Mouse {
    x: i32,
    y: i32,
    held: Option<Button>,
    modifiers: Modifiers,
    what: Mouse,
  },
  Touch {
    x: i32,
    y: i32,
    /// The same for all of one touch.
    id: u32,
    pen: bool,
    /// From 0 to 1.
    pressure: Option<f32>,
    what: Finger,
  },
  /// Files brought over the page from outside it.
  Drag {
    x: i32,
    y: i32,
    what: Dragged,
  },
  Key(Key),
  Text(String),
  Composition(String),
}

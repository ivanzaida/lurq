use super::PaletteColor;
use crate::node::{BackgroundColor, color::Color};

/// The mark drawn where the middle button went down while it scrolls (`middle_button_autoscroll`): a disc with a line
/// around it and a dot in the middle.
///
/// The default is in the palette's roles, so it goes with a light theme and a dark one.
/// [`ThemeAutoscrollMark::legacy`] is the white disc lurq drew on both through 0.88.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeAutoscrollMark {
  pub background: BackgroundColor,
  pub border_color: BackgroundColor,
  /// How thick the line around the disc is, in logical pixels.
  pub border_width: f32,
  pub dot_color: BackgroundColor,
  /// Of the disc, in logical pixels.
  pub radius: f32,
  /// Of the dot, in logical pixels.
  pub dot_radius: f32,
}

impl ThemeAutoscrollMark {
  pub fn legacy() -> Self {
    let grey = Color::new(75, 85, 99, 255);
    Self {
      background: Color::new(255, 255, 255, 230).into(),
      border_color: grey.into(),
      dot_color: grey.into(),
      ..Self::default()
    }
  }
}

impl Default for ThemeAutoscrollMark {
  fn default() -> Self {
    Self {
      background: BackgroundColor::Palette(PaletteColor::Popover),
      border_color: BackgroundColor::Palette(PaletteColor::MutedForeground),
      border_width: 1.0,
      dot_color: BackgroundColor::Palette(PaletteColor::MutedForeground),
      radius: 12.0,
      dot_radius: 2.5,
    }
  }
}

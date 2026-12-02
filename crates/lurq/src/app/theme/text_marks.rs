use std::sync::Arc;

use super::{PaletteColor, ThemePalette};
use crate::{
  components::SpanStyle,
  layout::text_style::{FontFeatures, FontStyle, FontWeight, TextStyle},
  node::{TextColor, color::Color},
};

/// How one mark of a styled text input changes the text it covers. Every
/// unset value keeps the text's own; colors are palette roles or colors.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextMarkStyle {
  pub font_family: Option<Arc<str>>,
  /// Multiplies the font size.
  pub font_size_scale: Option<f32>,
  pub weight: Option<FontWeight>,
  pub style: Option<FontStyle>,
  /// OpenType feature settings; replaces the text's settings.
  pub font_features: Option<FontFeatures>,
  pub color: Option<TextColor>,
  /// A fill behind the marked text, one per laid-out line.
  pub background: Option<TextColor>,
  /// Corner radius of the fill, in logical pixels.
  pub background_radius: f32,
  /// The room before and after the marked text, inside its fill, in logical pixels: the text beside it is moved
  /// by it, as inline code's box is in a document. None unless told.
  pub padding: f32,
  /// A line under the text, in its color.
  pub underline: bool,
  /// A line through the text, in its color.
  pub strikethrough: bool,
  /// How high the fill is, in place of its line's height, in logical pixels: a key's box.
  pub height: Option<f32>,
  /// How high the fill is by the size of the mark's type: that many times the size, and so many logical pixels
  /// more. The box of code in a sentence of a document, a line and a quarter of its type and its padding.
  pub height_of_type: Option<(f32, f32)>,
  /// A line inside the fill: its width in logical pixels, and its color.
  pub border: Option<(f32, TextColor)>,
}

impl TextMarkStyle {
  pub fn new() -> Self {
    Self::default()
  }
}

/// The look of each mark of styled text inputs
/// ([`TextInput::spans`](crate::components::TextInput::spans)). A run with
/// several marks takes them in the order code, bold, italic, underline,
/// strikethrough, link: a later mark's value wins where two set the same one.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeTextMarks {
  pub bold: TextMarkStyle,
  pub italic: TextMarkStyle,
  pub code: TextMarkStyle,
  pub strikethrough: TextMarkStyle,
  pub underline: TextMarkStyle,
  pub link: TextMarkStyle,
  /// A key (`<kbd>Ctrl</kbd>`), in place of `code`: `None` draws it as code.
  pub kbd: Option<TextMarkStyle>,
  /// Math in a sentence (`$x$`), in place of `code`: `None` draws it as code.
  pub math: Option<TextMarkStyle>,
  /// Markdown kept as it is written among words (a tag of HTML), in place of `code`: `None` draws it as code.
  pub source: Option<TextMarkStyle>,
  /// A small tag in a sentence, which a document that is read shows, in place of `code`: `None` draws it as
  /// code.
  pub tag: Option<TextMarkStyle>,
  /// The room from the box of a mark (code, a key, a tag) to a word beside it, where a space of the sentence
  /// stands between them: the space and as much more as makes this, in logical pixels. `None` leaves the space
  /// as it is. What a document spaces its keys by.
  pub box_gap: Option<f32>,
}

impl ThemeTextMarks {
  pub fn new() -> Self {
    Self::default()
  }

  /// The text style, fill and lines of a run with `style` over `base`.
  pub(crate) fn resolve(&self, style: &SpanStyle, base: &TextStyle, palette: &ThemePalette) -> ResolvedMarks {
    let mut resolved = ResolvedMarks {
      text: base.clone(),
      fill: None,
      padding: 0.0,
      underline: false,
      strikethrough: false,
      height: None,
      border: None,
    };
    // Code in the look of its form, where the theme has one for it.
    let code = match style.code_form {
      crate::components::CodeForm::Backticks => None,
      crate::components::CodeForm::Kbd => self.kbd.as_ref(),
      crate::components::CodeForm::Math => self.math.as_ref(),
      crate::components::CodeForm::Source => self.source.as_ref(),
      crate::components::CodeForm::Tag => self.tag.as_ref(),
    }
    .unwrap_or(&self.code);
    let marks = [
      (style.code, code),
      (style.bold, &self.bold),
      (style.italic, &self.italic),
      (style.underline, &self.underline),
      (style.strikethrough, &self.strikethrough),
      (style.link.is_some(), &self.link),
    ];
    for (_, mark) in marks.into_iter().filter(|(on, _)| *on) {
      resolved.apply(mark, palette);
    }
    resolved
  }
}

impl Default for ThemeTextMarks {
  fn default() -> Self {
    Self {
      bold: TextMarkStyle {
        weight: Some(FontWeight::Bold),
        ..TextMarkStyle::default()
      },
      italic: TextMarkStyle {
        style: Some(FontStyle::Italic),
        ..TextMarkStyle::default()
      },
      code: TextMarkStyle {
        font_family: Some(Arc::from("monospace")),
        font_size_scale: Some(0.92),
        background: Some(TextColor::Palette(PaletteColor::Card)),
        background_radius: 3.0,
        ..TextMarkStyle::default()
      },
      strikethrough: TextMarkStyle {
        strikethrough: true,
        ..TextMarkStyle::default()
      },
      underline: TextMarkStyle {
        underline: true,
        ..TextMarkStyle::default()
      },
      link: TextMarkStyle {
        color: Some(TextColor::Palette(PaletteColor::Primary)),
        underline: true,
        ..TextMarkStyle::default()
      },
      kbd: None,
      math: None,
      source: None,
      tag: None,
      box_gap: None,
    }
  }
}

/// A run's look once its marks are applied.
#[derive(Clone, PartialEq)]
pub(crate) struct ResolvedMarks {
  pub(crate) text: TextStyle,
  pub(crate) fill: Option<(Color, f32)>,
  /// The room before and after the run, inside its fill: the largest its marks give.
  pub(crate) padding: f32,
  pub(crate) underline: bool,
  pub(crate) strikethrough: bool,
  /// The height of the fill, in place of its line's, and a line inside it.
  pub(crate) height: Option<f32>,
  pub(crate) border: Option<(f32, Color)>,
}

impl ResolvedMarks {
  fn apply(&mut self, mark: &TextMarkStyle, palette: &ThemePalette) {
    let text = &mut self.text;
    if let Some(family) = &mark.font_family {
      text.font_family = family.clone();
    }
    if let Some(scale) = mark.font_size_scale.filter(|scale| scale.is_finite() && *scale > 0.0) {
      text.font_size *= scale;
    }
    if let Some(weight) = mark.weight {
      text.weight = weight;
    }
    if let Some(style) = mark.style {
      text.style = style;
    }
    if let Some(features) = &mark.font_features {
      text.font_features = features.clone();
    }
    if let Some(color) = mark.color.as_ref().and_then(|color| color.resolve(palette)) {
      text.color = color;
    }
    if let Some(color) = mark.background.as_ref().and_then(|color| color.resolve(palette)) {
      let radius = if mark.background_radius.is_finite() {
        mark.background_radius.max(0.0)
      } else {
        0.0
      };
      self.fill = Some((color, radius));
    }
    if mark.padding.is_finite() {
      self.padding = self.padding.max(mark.padding);
    }
    self.underline |= mark.underline;
    self.strikethrough |= mark.strikethrough;
    if let Some(height) = mark.height.filter(|height| height.is_finite() && *height > 0.0) {
      self.height = Some(height);
    }
    if let Some((times, more)) = mark.height_of_type {
      self.height = Some((self.text.font_size * times + more).max(0.0)).filter(|height| height.is_finite());
    }
    if let Some((width, color)) = &mark.border
      && let Some(color) = color.resolve(palette)
    {
      self.border = Some((width.max(0.0), color));
    }
  }
}

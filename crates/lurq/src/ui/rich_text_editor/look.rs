//! The looks of a document: how each kind of its paragraphs and each mark of its sentences is drawn, from the
//! parts of the `RichTextEditor` recipe. An editor and [`Markdown`](crate::components::Markdown) are both drawn
//! from it, so that one document looks the same read and edited, in either.

use super::*;
use crate::app::theme::{TextMarkStyle, ThemeTextMarks};

/// The looks of a document, from a `RichTextEditor` recipe resolved for what draws it.
pub(crate) struct DocumentLook<'a> {
  pub(crate) recipe: &'a ResolvedRecipe,
  /// What the bar over a block of code says of its language, where the editor was told
  /// ([`RichTextEditor::code_bar_label`]).
  pub(crate) code_bar_label: Option<&'a HeaderLabel>,
}

/// The recipe as a document that is read is drawn, in no editor's box (`Markdown`): read only, in the states the
/// app gives it, with `rules` over the theme's. Where `content` is given, the document's text is in that type in
/// place of the `Content` part's.
pub(crate) fn document_recipe(
  theme: &Theme,
  states: &[Name],
  rules: Option<&Recipe>,
  content: Option<&crate::layout::text_style::TextStyle>,
) -> ResolvedRecipe {
  let case = BoxStates {
    read_only: true,
    ..BoxStates::default()
  }
  .case(states.to_vec());
  let mut over = rules.cloned().unwrap_or_default();
  if let Some(text) = content {
    let color = theme.palette().text_color(text);
    over = over.base(RichTextEditorPart::Content, |s| {
      s.font_family(FontFamily::Named(text.font_family.clone()))
        .font_size(text.font_size)
        .weight(text.weight)
        .font_style(text.style)
        .line_height(text.line_height)
        .letter_spacing(text.letter_spacing)
        .foreground(color)
    });
  }
  theme.resolve::<RichTextEditor>(&case, Some(&over))
}

impl DocumentLook<'_> {
  /// The type of the document's text: the `Content` part's, in its color.
  pub(crate) fn text(&self) -> crate::layout::text_style::TextStyle {
    text_box::ink(self.theme(), &self.part(RichTextEditorPart::Content).rest())
  }

  /// The style of a part of the recipe.
  pub(crate) fn part(&self, part: impl Into<Name>) -> ResolvedPart {
    self.recipe.part(part)
  }

  pub(crate) fn theme(&self) -> &Theme {
    self.recipe.theme()
  }

  /// How each kind of paragraph is drawn, from the parts of the recipe: the content's type with what each
  /// kind's part lays over it, the room before its text, its marker, and the room between two paragraphs.
  pub(crate) fn paragraph_styles(&self) -> ParagraphStyles {
    let theme = self.theme();
    let content = self.part(RichTextEditorPart::Content).rest();
    let px = |value: &Option<crate::node::spacing_value::SpacingValue>| {
      value.as_ref().map_or(0.0, |value| value.resolve(&theme.spacing(), 0.0))
    };
    let length = |length: Option<Length>| match length.and_then(|length| length.resolve(theme)) {
      Some(crate::node::dimension::Dimension::Px(px)) => px,
      _ => 0.0,
    };
    let ink =
      |part: &PartStyle, fallback: PaletteColor| part.foreground.clone().unwrap_or(TextColor::Palette(fallback));
    let room = |value: Option<&crate::node::spacing_value::SpacingValue>| {
      value.map_or(0.0, |value| value.resolve(&theme.spacing(), 0.0))
    };
    let kind = |part: RichTextEditorPart| {
      let over = self.part(part).rest();
      let text = content.clone().merged(&over).text.resolve(theme);
      let mut style = ParagraphStyle::new()
        .font_size(text.font_size)
        .weight(text.weight)
        .line_height(text.line_height)
        .font_family(text.font_family.clone())
        .indent(px(&over.padding_start))
        .padding_y(
          room(over.padding_top.as_ref().or(over.padding_y.as_ref())),
          room(over.padding_bottom.as_ref().or(over.padding_y.as_ref())),
        );
      if let Some(gap) = &over.gap {
        style = style.item_gap(room(Some(gap)));
      }
      if let Some(color) = &over.foreground {
        style = style.color(color.clone());
      }
      (style, over)
    };
    let tint = |fill: &Option<crate::node::BackgroundColor>| match fill {
      Some(crate::node::BackgroundColor::Palette(role)) => Some(TextColor::Palette(role.clone())),
      Some(crate::node::BackgroundColor::Color(color)) => Some(TextColor::Color(*color)),
      _ => None,
    };
    let corner = |part: &PartStyle| {
      part
        .radius
        .as_ref()
        .map_or(0.0, |radius| radius.resolve(&theme.radii()).top_left)
    };
    let edge_of = |part: &PartStyle| match &part.border {
      Some(border) => (
        border.width.resolve(&theme.border_sizes()),
        match &border.color {
          crate::node::BackgroundColor::Palette(role) => TextColor::Palette(role.clone()),
          crate::node::BackgroundColor::Color(color) => TextColor::Color(*color),
          _ => TextColor::Palette(PaletteColor::Border),
        },
      ),
      None => (0.0, TextColor::Palette(PaletteColor::Border)),
    };
    let dot = self.part(RichTextEditorPart::BulletMark).rest();
    let number = self.part(RichTextEditorPart::OrderedMark).rest();
    // A number in a type of its own, where the mark's part says one.
    let (mut ordered, ordered_part) = kind(RichTextEditorPart::Ordered);
    let typed = &number.text;
    if typed.role.is_some() || typed.family.is_some() || typed.size.is_some() || typed.weight.is_some() {
      let text = content
        .clone()
        .merged(&ordered_part)
        .merged(&number)
        .text
        .resolve(theme);
      if typed.role.is_some() || typed.family.is_some() {
        ordered = ordered.marker_font_family(text.font_family.clone());
      }
      if typed.role.is_some() || typed.size.is_some() {
        ordered = ordered.marker_font_size(text.font_size);
      }
      if typed.role.is_some() || typed.weight.is_some() {
        ordered = ordered.marker_weight(text.weight);
      }
    }
    let check = self.part(RichTextEditorPart::ChecklistMark).rest();
    let check_on = check
      .clone()
      .merged(&self.part(RichTextEditorPart::ChecklistMarkChecked).rest());
    let tick = theme.icon(icons::CHECK);
    let check_mark = |part: &PartStyle| {
      let (edge_width, edge) = edge_of(part);
      ParagraphMarker::Check {
        size: match length(part.width) {
          0.0 => 14.0,
          size => size,
        },
        gap: px(&part.gap),
        radius: corner(part),
        edge_width,
        edge,
        fill: tint(&part.background).unwrap_or(TextColor::Palette(PaletteColor::Primary)),
        tick: part
          .foreground
          .clone()
          .unwrap_or(TextColor::Palette(PaletteColor::PrimaryForeground)),
        icon: tick.clone(),
      }
    };
    let (checklist, _) = kind(RichTextEditorPart::Checklist);
    let mut checked = checklist.clone();
    if let Some(color) = &self.part(RichTextEditorPart::ChecklistChecked).rest().foreground {
      checked = checked.color(color.clone());
    }
    let (divider, divider_part) = kind(RichTextEditorPart::Divider);
    let divider = divider.marker(ParagraphMarker::Rule {
      thickness: match length(divider_part.height) {
        0.0 => 1.0,
        thickness => thickness,
      },
      color: tint(&divider_part.background).unwrap_or(TextColor::Palette(PaletteColor::Border)),
    });
    // A table's cells: the room round the text of each is its part's padding, and what the table's part says is
    // told with the cells under the head.
    let table_part = self.part(RichTextEditorPart::Table).rest();
    let written = content.text.resolve(theme).font_size;
    let cell_of = |part: RichTextEditorPart| {
      let (style, over) = kind(part);
      // A part that says no size is in the document's: the content's at the scale of the theme's Markdown.
      let scale = match part {
        RichTextEditorPart::TableHeader => theme.markdown().table_header.text.font_size_scale,
        _ => theme.markdown().table_cell.text.font_size_scale,
      }
      .filter(|scale| over.text.size.is_none() && over.text.role.is_none() && scale.is_finite() && *scale > 0.0);
      let style = match scale {
        Some(scale) => style.font_size(written * scale),
        None => style,
      };
      let style = style
        .indent(room(over.padding_start.as_ref().or(over.padding_x.as_ref())))
        .padding_y(room(over.padding_top.as_ref().or(over.padding_y.as_ref())), 0.0);
      let mut style = match tint(&over.background) {
        Some(fill) => style.background(fill, 0.0),
        None => style,
      };
      style.background_radius = corner(&table_part);
      style
    };
    let header_cell = cell_of(RichTextEditorPart::TableHeader);
    let cell = match edge_of(&table_part) {
      (width, color) if width > 0.0 => cell_of(RichTextEditorPart::TableCell).edge(width, color),
      _ => cell_of(RichTextEditorPart::TableCell),
    };
    let stripe = tint(&self.part(RichTextEditorPart::TableStripe).rest().background);
    let column_min_width = length(table_part.min_width);
    let bar = self.part(RichTextEditorPart::QuoteMark).rest();
    let (code, code_part) = kind(RichTextEditorPart::CodeBlock);
    let code = match tint(&code_part.background) {
      Some(fill) => code.background(fill, corner(&code_part)),
      None => code,
    }
    .joined(true);
    // The edge of a block of code, where its part gives it a border: a code card's.
    let code = match edge_of(&code_part) {
      (width, color) if width > 0.0 => code.edge(width, color),
      _ => code,
    };
    // The bar that names a block's language, where the part gives it a height.
    let bar_part = self.part(RichTextEditorPart::CodeBar).rest();
    let code = match length(bar_part.height) {
      0.0 => code,
      height => {
        let text = content.clone().merged(&code_part).merged(&bar_part).text.resolve(theme);
        let mut header = ParagraphHeader::new(height, px(&bar_part.padding_start))
          .font_family(text.font_family.clone())
          .font_size(text.font_size)
          .weight(text.weight);
        if let Some(color) = &bar_part.foreground {
          header = header.color(color.clone());
        }
        if let Some(label) = self.code_bar_label {
          header = header.label(label.clone());
        }
        if let Some(fill) = tint(&bar_part.background) {
          header = header.background(fill);
        }
        if let Some(line) = &bar_part.underline {
          let color = match &line.color {
            crate::node::BackgroundColor::Palette(role) => TextColor::Palette(role.clone()),
            crate::node::BackgroundColor::Color(color) => TextColor::Color(*color),
            _ => TextColor::Palette(PaletteColor::Border),
          };
          header = header.line(line.width.resolve(&theme.border_sizes()), color);
        }
        code.header(header)
      }
    };
    let mut styles = ParagraphStyles::new()
      .gap(px(&content.gap))
      .column_min_width(column_min_width)
      .with(ParagraphKind::cell(0, false), cell)
      .with(ParagraphKind::cell(0, true), header_cell);
    styles.stripe = stripe;
    // The type of a part that says no size: the content's at the scale the theme's Markdown gives what a note and
    // a `<details>` block hold (14 in a document of 15).
    let in_document = |style: ParagraphStyle, over: &PartStyle| {
      if over.text.size.is_none() && over.text.role.is_none() {
        style.font_size(written * 14.0 / 15.0)
      } else {
        style
      }
    };
    let across = |over: &PartStyle| room(over.padding_start.as_ref().or(over.padding_x.as_ref()));
    let across_end = |over: &PartStyle| room(over.padding_end.as_ref().or(over.padding_x.as_ref()));
    let (above, under) = (
      |over: &PartStyle| room(over.padding_top.as_ref().or(over.padding_y.as_ref())),
      |over: &PartStyle| room(over.padding_bottom.as_ref().or(over.padding_y.as_ref())),
    );
    // A note of each sort: its fill and its bar in the color of the sort, its title in the locale's word.
    let locale = crate::ui::current_locale();
    let words = &locale.editing;
    let note_title = self.part(RichTextEditorPart::NoteTitle).rest();
    let note_mark = self.part(RichTextEditorPart::NoteMark).rest();
    for sort in NoteKind::ALL {
      let (variant, icon, title) = match sort {
        NoteKind::Note => (AlertVariant::Info, icons::INFO, &words.note),
        NoteKind::Tip => (AlertVariant::Success, icons::LIGHTBULB, &words.tip),
        NoteKind::Important => (AlertVariant::Neutral, icons::MEGAPHONE, &words.important),
        NoteKind::Warning => (AlertVariant::Warning, icons::WARNING, &words.warning),
        NoteKind::Caution => (AlertVariant::Destructive, icons::ALERT_OCTAGON, &words.caution),
      };
      let (style, over) = kind(RichTextEditorPart::Note);
      let titled = content.clone().merged(&note_title).text.resolve(theme);
      let title_size = titled.font_size;
      let side = match length(note_mark.height) {
        0.0 => 16.0,
        side => side,
      };
      // The band: the room over the note, its title's line and the room under the title.
      let line = (title_size * titled.line_height).max(side);
      let mut header = ParagraphHeader::new(above(&over) + line + px(&note_title.gap), across(&over))
        .font_family(titled.font_family.clone())
        .font_size(title_size)
        .weight(titled.weight)
        .color(TextColor::Palette(variant.accent()))
        .title(title.clone())
        .padding_y(above(&over), px(&note_title.gap));
      if let Some(icon) = theme.icon(icon) {
        header = header.icon(icon, side, px(&note_mark.gap));
      }
      let style = in_document(style, &over)
        .indent(across(&over))
        .indent_end(across_end(&over))
        .padding_y(0.0, under(&over))
        .background(TextColor::Palette(variant.tint()), corner(&over))
        .marker(ParagraphMarker::Bar {
          width: length(note_mark.width),
          color: TextColor::Palette(variant.accent()),
        })
        .header(header);
      styles = styles.with(ParagraphKind::Note(sort), style);
    }
    // A `<details>` block: its summary on its fill with the chevron before it, what it holds under it, one edge
    // round both.
    let details = self.part(RichTextEditorPart::Details).rest();
    let details_mark = self.part(RichTextEditorPart::DetailsMark).rest();
    let chevron = match length(details_mark.width) {
      0.0 => 16.0,
      side => side,
    };
    let boxed = |style: ParagraphStyle| match edge_of(&details) {
      (width, color) if width > 0.0 => style.edge(width, color),
      _ => style,
    };
    let (summary, summary_part) = kind(RichTextEditorPart::DetailsSummary);
    let mut summary = in_document(summary, &summary_part)
      .indent(across(&summary_part) + chevron + px(&details_mark.gap))
      .padding_y(above(&summary_part), under(&summary_part));
    summary = match tint(&summary_part.background) {
      Some(fill) => summary.background(fill, corner(&details)),
      None => summary,
    };
    // The corners of the block's edge, whatever fill its summary has.
    summary.background_radius = corner(&details);
    if let (Some(open), Some(closed)) = (theme.icon(icons::CHEVRON_DOWN), theme.icon(icons::CHEVRON_RIGHT)) {
      summary = summary.marker(ParagraphMarker::Fold {
        size: chevron,
        gap: px(&details_mark.gap),
        color: ink(&details_mark, PaletteColor::Foreground),
        open,
        closed,
      });
    }
    let (detail, detail_part) = kind(RichTextEditorPart::DetailsContent);
    let detail = in_document(detail, &detail_part)
      .indent(across(&detail_part))
      .indent_end(across_end(&detail_part))
      .padding_y(above(&detail_part), under(&detail_part));
    // A footnote: its label in the mark's type and color, before its text.
    let footnote_mark = self.part(RichTextEditorPart::FootnoteMark).rest();
    let (mut footnote, footnote_part) = kind(RichTextEditorPart::Footnote);
    let labelled = &footnote_mark.text;
    if labelled.role.is_some() || labelled.family.is_some() || labelled.size.is_some() || labelled.weight.is_some() {
      let text = content
        .clone()
        .merged(&footnote_part)
        .merged(&footnote_mark)
        .text
        .resolve(theme);
      if labelled.role.is_some() || labelled.family.is_some() {
        footnote = footnote.marker_font_family(text.font_family.clone());
      }
      if labelled.role.is_some() || labelled.size.is_some() {
        footnote = footnote.marker_font_size(text.font_size);
      }
      if labelled.role.is_some() || labelled.weight.is_some() {
        footnote = footnote.marker_weight(text.weight);
      }
    }
    let footnote = footnote.marker(ParagraphMarker::Label {
      gap: px(&footnote_mark.gap),
      color: ink(&footnote_mark, PaletteColor::Info),
    });
    let styles = styles
      .with(ParagraphKind::Summary { open: false }, boxed(summary))
      .with(ParagraphKind::Detail, boxed(detail))
      .with(ParagraphKind::Footnote { label: "" }, footnote);
    // A heading of each level: its part's type, and a line under it where the part has an underline.
    let heading = |part: RichTextEditorPart| {
      let (mut style, over) = kind(part);
      if let Some(line) = &over.underline {
        let color = match &line.color {
          crate::node::BackgroundColor::Palette(role) => TextColor::Palette(role.clone()),
          crate::node::BackgroundColor::Color(color) => TextColor::Color(*color),
          _ => TextColor::Palette(PaletteColor::Border),
        };
        style.rule_under = Some((line.width.resolve(&theme.border_sizes()), color));
      }
      style
    };
    styles
      .with(ParagraphKind::Heading(1), heading(RichTextEditorPart::Heading1))
      .with(ParagraphKind::Heading(2), heading(RichTextEditorPart::Heading2))
      .with(ParagraphKind::Heading(3), heading(RichTextEditorPart::Heading3))
      .with(ParagraphKind::Heading(4), heading(RichTextEditorPart::Heading4))
      .with(ParagraphKind::Heading(5), heading(RichTextEditorPart::Heading5))
      .with(ParagraphKind::Heading(6), heading(RichTextEditorPart::Heading6))
      .with(
        ParagraphKind::bullet(),
        kind(RichTextEditorPart::Bullet).0.marker(ParagraphMarker::Dot {
          size: length(dot.width),
          gap: px(&dot.gap),
          color: ink(&dot, PaletteColor::MutedForeground),
        }),
      )
      .with(
        ParagraphKind::ordered(),
        ordered.marker(ParagraphMarker::Number {
          gap: px(&number.gap),
          color: ink(&number, PaletteColor::MutedForeground),
        }),
      )
      .with(
        ParagraphKind::Quote,
        kind(RichTextEditorPart::Quote).0.marker(ParagraphMarker::Bar {
          width: length(bar.width),
          color: ink(&bar, PaletteColor::Border),
        }),
      )
      .with(ParagraphKind::Code { language: None }, code)
      .with(ParagraphKind::checklist(false), checklist.marker(check_mark(&check)))
      .with(ParagraphKind::checklist(true), checked.marker(check_mark(&check_on)))
      .with(ParagraphKind::Divider, divider)
  }

  /// The look of the marks of a sentence: the theme's ([`Theme::text_marks`]), with what the recipe's `InlineCode`
  /// part says over its code. What the theme's marks leave unsaid is the design system's: code as
  /// `ui::InlineCode` draws it, a key and a tag as `ui::Kbd` and a secondary `ui::Badge` do, the type of the
  /// part's label in the part's box, math in the type of code, in no box, and a box the gap of the theme's
  /// Markdown from a word a space parts it from.
  pub(crate) fn text_marks(&self) -> ThemeTextMarks {
    let theme = self.theme();
    let written = self.text().font_size.max(1.0);
    let part = self.part(RichTextEditorPart::InlineCode).rest();
    let across = part.padding_start.as_ref().or(part.padding_x.as_ref());
    let mut marks = ThemeTextMarks::clone(&theme.text_marks());
    // Code the theme's marks leave as lurq gives it is the design system's inline code: its type at the size it
    // has in a document of this type, on its fill, with its room, in a box a line and a quarter of its type high.
    if marks.code == ThemeTextMarks::default().code {
      let code = theme.resolve::<crate::ui::InlineCode>(&crate::ui::Case::new(), None);
      let label = code.part(crate::ui::InlineCodePart::Label).rest();
      let text = label.text.resolve(theme);
      let mut mark = TextMarkStyle {
        font_family: Some(text.font_family.clone()),
        font_size_scale: Some(text.font_size / written),
        color: label.foreground.clone(),
        ..TextMarkStyle::default()
      };
      if let Some(fill) = crate::ui::fill_of(&code.part(crate::ui::InlineCodePart::Root), 0..0) {
        mark.background = Some(fill.color.clone());
        mark.background_radius = fill.radius;
        mark.padding = fill.padding.0.max(0.0);
        mark.border = fill.border.clone();
        mark.height_of_type = Some((1.25, 2.0 * fill.padding.1));
      }
      marks.code = mark;
    }
    match &part.background {
      Some(crate::node::BackgroundColor::Palette(role)) => {
        marks.code.background = Some(TextColor::Palette(role.clone()));
      }
      Some(crate::node::BackgroundColor::Color(color)) => marks.code.background = Some(TextColor::Color(*color)),
      _ => {}
    }
    if let Some(radius) = &part.radius {
      marks.code.background_radius = radius.resolve(&theme.radii()).top_left;
    }
    if let Some(across) = across {
      marks.code.padding = across.resolve(&theme.spacing(), 0.0);
    }
    // What a part says of a mark's words, over the mark: their color and their type.
    let worded = |mark: &mut TextMarkStyle, part: &PartStyle| {
      if let Some(color) = &part.foreground {
        mark.color = Some(color.clone());
      }
      let told = &part.text;
      if told.role.is_none()
        && told.family.is_none()
        && told.size.is_none()
        && told.weight.is_none()
        && told.style.is_none()
      {
        return;
      }
      let text = told.resolve(theme);
      if told.role.is_some() || told.family.is_some() {
        mark.font_family = Some(text.font_family.clone());
      }
      if told.role.is_some() || told.size.is_some() {
        mark.font_size_scale = Some(text.font_size / written);
      }
      if told.role.is_some() || told.weight.is_some() {
        mark.weight = Some(text.weight);
      }
      if told.style.is_some() {
        mark.style = told.style;
      }
    };
    worded(&mut marks.code, &part);
    for (mark, part) in [
      (&mut marks.bold, RichTextEditorPart::Bold),
      (&mut marks.italic, RichTextEditorPart::Italic),
      (&mut marks.underline, RichTextEditorPart::Underline),
      (&mut marks.strikethrough, RichTextEditorPart::Strikethrough),
    ] {
      worded(mark, &self.part(part).rest());
    }
    // A key and a tag: the type of the part's label, told against the document's, in the part's box.
    let boxed = |label: &PartStyle, fill: Option<TextHighlight>| {
      let text = label.text.resolve(theme);
      let mut mark = TextMarkStyle {
        font_family: Some(text.font_family.clone()),
        font_size_scale: Some(text.font_size / written),
        weight: Some(text.weight),
        color: label.foreground.clone(),
        ..TextMarkStyle::default()
      };
      if let Some(fill) = fill {
        mark.background = Some(fill.color.clone());
        mark.background_radius = fill.radius;
        mark.padding = fill.padding.0.max(0.0);
        mark.border = fill.border.clone();
        // The box is as high as its part says: the fill's padding down holds that height.
        mark.height = Some(fill.padding.1);
      }
      mark
    };
    if marks.kbd.is_none() {
      let key = theme.resolve::<crate::ui::Kbd>(&crate::ui::Case::new(), None);
      marks.kbd = Some(boxed(&key.part(crate::ui::KbdPart::Label).rest(), key_fill(theme)));
    }
    if marks.tag.is_none() {
      let badge = theme.resolve::<crate::ui::Badge>(
        &crate::ui::Case::new().variant(crate::ui::BadgeVariant::Secondary),
        None,
      );
      marks.tag = Some(boxed(&badge.part(crate::ui::BadgePart::Label).rest(), tag_fill(theme)));
    }
    // Math in a sentence is in the type of code, in no box.
    if marks.math.is_none() {
      marks.math = Some(TextMarkStyle {
        background: None,
        padding: 0.0,
        border: None,
        height: None,
        height_of_type: None,
        ..marks.code.clone()
      });
    }
    if marks.box_gap.is_none() {
      marks.box_gap = Some(theme.markdown().box_gap).filter(|gap| gap.is_finite() && *gap > 0.0);
    }
    marks
  }
}

/// The fill behind a key in a sentence: `ui::Kbd`'s box, as the theme draws it, as high as its part says.
fn key_fill(theme: &Theme) -> Option<TextHighlight> {
  let key = theme
    .resolve::<crate::ui::Kbd>(&crate::ui::Case::new(), None)
    .part(crate::ui::KbdPart::Key);
  let height = match key.rest().height.and_then(|height| height.resolve(theme)) {
    Some(crate::node::dimension::Dimension::Px(px)) => px,
    _ => 20.0,
  };
  crate::ui::fill_of(&key, 0..0).map(|fill| {
    let across = fill.padding.0;
    fill.padding(across, height)
  })
}

/// The fill behind a tag in a sentence: a secondary `ui::Badge`'s box, as high as its part says.
fn tag_fill(theme: &Theme) -> Option<TextHighlight> {
  let badge = theme
    .resolve::<crate::ui::Badge>(
      &crate::ui::Case::new().variant(crate::ui::BadgeVariant::Secondary),
      None,
    )
    .part(crate::ui::BadgePart::Root);
  let height = match badge.rest().height.and_then(|height| height.resolve(theme)) {
    Some(crate::node::dimension::Dimension::Px(px)) => px,
    _ => 22.0,
  };
  crate::ui::fill_of(&badge, 0..0).map(|fill| {
    let across = fill.padding.0;
    fill.padding(across, height)
  })
}

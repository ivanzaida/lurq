//! A document drawn by the engine of a text input: its source read into a [`RichText`], its looks made from the
//! theme's Markdown, and the whole a [`TextInput`] that is a document ([`TextInput::document`]). The same engine a
//! rich text editor types in, so that a document is laid out read as it is edited.

use std::{
  cell::{Cell, RefCell},
  collections::{HashMap, HashSet},
  sync::Arc,
};

use parking_lot::Mutex;

use super::{LinkTooltip, MarkdownLink, MarkdownProps, TaskCallback, TooltipHover, heading_style};
use crate::{
  app::theme::{IconGlyph, MarkdownInlineStyle, PaletteColor, TextMarkStyle, Theme, ThemeMarkdown, ThemeTextMarks},
  components::{
    Column, InlineObject, InlineObjectKind, OBJECT_CHARACTER, ParagraphHeader, ParagraphKind, ParagraphMarker,
    ParagraphStyle, ParagraphStyles, RichText, StyledSpan, Text, TextInput,
    styled_text::{Counts, FOOTNOTE_LINK, InputLinks, ListRead, NoteKind, Shown, ShownWith, paragraph_ranges},
  },
  core::Signal,
  layout::{
    Alignment,
    text_style::{FontWeight, TextStyle},
  },
  markdown::{MarkdownBlock, MarkdownDocument},
  node::{Element, NodeUpdate, TextColor, dimension::Dimension, text_highlight::TextHighlight},
  ui::{AlertVariant, Blockquote, BlockquotePart, BlockquoteState, Case, Checkbox, icons},
};

/// What a document keeps over its renders, where it is mounted: the signals its input reads.
#[derive(Clone)]
pub(super) struct Held {
  pub(super) text: Signal<String>,
  pub(super) spans: Signal<Vec<StyledSpan>>,
  pub(super) kinds: Signal<Vec<ParagraphKind>>,
  pub(super) objects: Signal<Vec<InlineObject>>,
}

impl Held {
  /// What a document built once holds: nothing of it outlives the build.
  pub(super) fn new() -> Self {
    Self {
      text: Signal::new(String::new()),
      spans: Signal::new(Vec::new()),
      kinds: Signal::new(Vec::new()),
      objects: Signal::new(Vec::new()),
    }
  }

  /// Makes the signals say `document`, where they do not.
  fn set(&self, document: &RichText) {
    if self.text.with_untracked(|text| *text != document.text) {
      self.text.set(document.text.clone());
    }
    if self.spans.with_untracked(|spans| *spans != document.spans) {
      self.spans.set(document.spans.clone());
    }
    if self.kinds.with_untracked(|kinds| *kinds != document.paragraphs) {
      self.kinds.set(document.paragraphs.clone());
    }
    if self.objects.with_untracked(|objects| *objects != document.objects) {
      self.objects.set(document.objects.clone());
    }
  }
}

/// What follows a link of a document: the app's hooks, the router, and the way to a footnote.
pub(super) struct Follow {
  /// Told of every press on a link first.
  pub(super) activate: Option<super::MarkdownLinkActivator>,
  /// Told of a link asked for beside what is open.
  pub(super) aside: Option<super::MarkdownLinkActivator>,
  /// What a plain press and Enter do: the app's `on_link_select`, the router, a jump to a footnote.
  pub(super) select: Option<Arc<dyn Fn(&MarkdownLink) + Send + Sync>>,
  /// Where the tooltips of the links are kept for what shows them.
  pub(super) tooltips: Option<(TooltipHover, Arc<Mutex<Vec<LinkTooltip>>>)>,
  /// What is told that a `<details>` block is turned, with its place among the document's: none, and the block
  /// is turned for the element that is built alone.
  pub(super) turn: Option<Arc<dyn Fn(usize) + Send + Sync>>,
  /// Whether a jump inside the document lands: a footnote then has the way back after it.
  pub(super) jumps: bool,
}

/// A document drawn: its element, and the text it shows, which its highlights index.
pub(super) struct Drawn {
  pub(super) element: Element,
  pub(super) text: String,
  /// The byte of the element's text a jump it was asked to land lands on, where the document has it.
  pub(super) landed: Option<usize>,
}

/// What the parts of one document are drawn with: the document itself, and what an app's list view draws of
/// its lists ([`MarkdownList`](super::MarkdownList)), each a document of some of its blocks.
pub(super) struct Scene<'a> {
  pub(super) props: &'a MarkdownProps,
  pub(super) ui: &'a Theme,
  /// The Markdown theme, its colors resolved.
  pub(super) look: &'a ThemeMarkdown,
  pub(super) follow: &'a Follow,
  /// The number of each footnote the text refers to, by its label.
  numbers: &'a HashMap<String, usize>,
  mount: Option<&'a dyn super::mounted_code::MountCode>,
  /// The `<details>` blocks a person turned from how the source says they are, by their place among the
  /// document's.
  turned: &'a [usize],
  /// How many links, tasks, `<details>` blocks and blocks of code of the document were drawn so far: what gives
  /// the next of each its place among the document's, whichever part draws it.
  counts: Cell<Counts>,
}

/// Draws `document` as `props` say, in `theme`, the Markdown theme `look` with its colors resolved. `anchor` is
/// the ref the document's element takes, for what scrolls to a byte of its text, and where a jump goes: to a
/// footnote ([`FOOTNOTE_LINK`] and its label) or back to where the text first refers to one
/// ([`REFERENCE_LINK`] and its label). `turned` are the `<details>` blocks a person turned from how the source
/// says they are, by their place among the document's.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
  props: &MarkdownProps,
  document: &MarkdownDocument,
  ui: &Theme,
  look: &ThemeMarkdown,
  held: &Held,
  follow: Follow,
  anchor: Option<(crate::core::ElementRef, &str)>,
  mount: Option<&dyn super::mounted_code::MountCode>,
  turned: &[usize],
) -> Drawn {
  let numbers = super::footnote_numbers(document);
  let scene = Scene {
    props,
    ui,
    look,
    follow: &follow,
    numbers: &numbers,
    mount,
    turned,
    counts: Cell::default(),
  };
  let base = super::document_style(&props.style, ui);
  build(&scene, &document.blocks, &base, held, 0, Some(anchor))
}

/// Draws `blocks` of the document of `scene` in the type `base`: the document itself, or a part of it an app's
/// list view draws. `said` is where the text of these blocks starts in the text the whole document shows, which
/// its highlights index. `whole` is given for the document itself, with where a jump lands ([`draw`]): it alone
/// has its footnotes at its end and the way back from them.
pub(super) fn build(
  scene: &Scene<'_>,
  blocks: &[MarkdownBlock],
  base: &TextStyle,
  held: &Held,
  said: usize,
  whole: Option<Option<(crate::core::ElementRef, &str)>>,
) -> Drawn {
  let Scene {
    props,
    ui,
    look,
    follow,
    numbers,
    mount,
    turned,
    ..
  } = *scene;
  // What the app drew in place of lists, in the order of the text.
  let views: RefCell<Vec<Option<Element>>> = RefCell::default();
  let mut draw_list = |list: &ListRead<'_>, counts: &mut Counts| -> Option<String> {
    let view = props.list_view.as_ref()?;
    scene.counts.set(*counts);
    let tooltips = follow.tooltips.as_ref().map(|(_, tooltips)| tooltips.lock().len());
    let drawn = super::list_view::ListDrawn {
      said: list.said,
      text: RefCell::default(),
    };
    let element = view(&super::MarkdownList {
      ordered: list.ordered,
      start: list.start,
      items: list.items,
      style: base,
      theme: look,
      scene,
      drawn: &drawn,
    });
    let Some(element) = element else {
      // A view that declines draws nothing that stays: what it drew to decide is forgotten, so that the list's
      // own links, tasks and blocks are numbered as if it had not.
      scene.counts.set(*counts);
      if let (Some((_, tooltips)), Some(kept)) = (&follow.tooltips, tooltips) {
        tooltips.lock().truncate(kept);
      }
      return None;
    };
    *counts = scene.counts.get();
    views.borrow_mut().push(Some(element));
    Some(drawn.text.take())
  };
  let Shown {
    rich: read,
    links,
    tasks,
    codes,
    counts,
  } = RichText::shown(
    blocks,
    ShownWith {
      numbers,
      turned,
      counts: scene.counts.get(),
      on_list: props.list_view.is_some().then_some(&mut draw_list),
    },
  );
  scene.counts.set(counts);
  let mut views = views.into_inner();
  // The tasks of these blocks, in their order: the paragraph of each, its place among the document's tasks,
  // whether it is done, and its words, which name its box to what reads the tree.
  let tasks: Vec<(usize, usize, bool, String)> = {
    let ranges = paragraph_ranges(&read.text);
    tasks
      .into_iter()
      .filter_map(|(paragraph, index)| match read.paragraphs.get(paragraph)?.leaf() {
        ParagraphKind::Checklist { checked, .. } => Some((
          paragraph,
          index,
          checked,
          read.text[ranges.get(paragraph)?.clone()].to_owned(),
        )),
        _ => None,
      })
      .collect()
  };
  // The text these blocks show has the code of each block of code, and the text of what the app drew in place
  // of each list, where the input has one character. A highlight is told in the first, and drawn in the second,
  // by the block of code or by what the app drew.
  let (shown, held_texts) = shown_text(&read);
  let highlights: Vec<TextHighlight> = props
    .highlights
    .iter()
    .filter_map(|highlight| {
      let start = highlight.range.start.saturating_sub(said).min(shown.len());
      let end = highlight.range.end.saturating_sub(said).min(shown.len());
      (start < end).then(|| TextHighlight {
        range: start..end,
        ..highlight.clone()
      })
    })
    .collect();
  // The way back from a footnote: the arrow, 12 in the footnote's type.
  let back = ui
    .icon(icons::ENTER)
    .filter(|_| whole.is_some() && follow.jumps)
    .map(|icon| {
      let mut style = MarkdownInlineStyle::default();
      style.text.font_family = Some(icon.family.clone());
      style.text.font_size_scale = Some(12.0 / look.footnote.apply(base).font_size.max(1.0));
      super::presented::Back {
        numbers,
        glyph: icon.glyph,
        style,
      }
    });
  let presented = super::presented::present(read, &links, props.link_presentation.as_ref(), look, back.as_ref());
  let rich = &presented.rich;
  held.set(rich);
  let styles = paragraph_styles(look, ui, base);
  let ranges = paragraph_ranges(&rich.text);
  let anchor = whole.flatten();
  // Where a jump lands: where the footnote starts, or where the text first refers to it.
  let landed = anchor.as_ref().and_then(|(_, target)| {
    if let Some(label) = target.strip_prefix(REFERENCE_LINK) {
      let to = format!("{FOOTNOTE_LINK}{label}");
      let first = presented.links.iter().find(|link| link.link.destination() == to)?;
      return Some(first.label.start);
    }
    let mark = format!("{}.", numbers.get(target.strip_prefix(FOOTNOTE_LINK)?)?);
    let at = rich
      .paragraphs
      .iter()
      .position(|kind| matches!(kind.leaf(), ParagraphKind::Footnote { label } if label == mark))?;
    Some(ranges.get(at)?.start)
  });
  // A picture alone in its paragraph is a figure, with its caption under it.
  let alone: HashSet<usize> = rich
    .objects
    .iter()
    .filter(|object| {
      let paragraph = &ranges[crate::components::styled_text::paragraph_of(&ranges, object.at)];
      rich.text[paragraph.clone()].trim() == OBJECT_CHARACTER.to_string()
    })
    .map(|object| object.at)
    .collect();
  let (caption, picture_theme) = (look.image_caption.apply(base), (look.clone(), base.clone(), ui.clone()));
  let (mut highlights, mut in_held) = split_highlights(&highlights, &held_texts);
  for highlight in &mut highlights {
    highlight.range = presented.range(highlight.range.clone());
  }
  // The place of the object being built among those that hold text, among the blocks of code and among what
  // the app drew.
  let (mut holder, mut code, mut view) = (0, 0, 0);
  let mut input = TextInput::styled(held.text.clone(), base.clone())
    .spans(held.spans.clone())
    .paragraphs(held.kinds.clone(), styles)
    .objects(held.objects.clone(), |object| {
      match object.kind {
        InlineObjectKind::Code => {
          let marked = in_held.get_mut(holder).map(std::mem::take).unwrap_or_default();
          let ordinal = codes.get(code).copied().unwrap_or(code);
          (holder, code) = (holder + 1, code + 1);
          return code_block(props, object, ordinal, marked, ui, mount);
        }
        InlineObjectKind::View => {
          let drawn = views.get_mut(view).and_then(Option::take);
          (holder, view) = (holder + 1, view + 1);
          return drawn.unwrap_or_else(|| Column::new().into());
        }
        _ => {}
      }
      let (look, base, ui) = &picture_theme;
      let picture = picture(object, look, base, ui);
      if !alone.contains(&object.at) {
        return picture;
      }
      let words = object
        .title
        .as_deref()
        .filter(|title| !title.is_empty())
        .unwrap_or(&object.label);
      let mut figure = Column::new().spacing(8.0).align_items(Alignment::Center).child(picture);
      if !words.is_empty() {
        figure = figure.child(Text::styled(words, caption.clone()));
      }
      figure.into()
    })
    .marker_elements(
      tasks
        .into_iter()
        .map(|(paragraph, index, checked, words)| {
          (
            paragraph,
            task_box(index, checked, &words, props.on_task_change.clone(), ui),
          )
        })
        .collect(),
    )
    .text_marks(text_marks(look, ui))
    .generated(presented.generated.clone())
    .links(InputLinks {
      presenter: None,
      shown: Some(presented.links.clone().into()),
      follow: true,
      on_open_aside: follow.aside.clone(),
      on_activate: follow.activate.clone(),
      on_follow: follow.select.clone(),
      theme: Arc::new(look.clone()),
      tooltips: follow.tooltips.clone(),
    })
    .folds_details(true)
    .highlights(highlights)
    .multiline()
    .document(props.selectable)
    .fits_content(props.fit_content)
    .cursor(crate::node::CursorIcon::Default);
  if let Some(turn) = follow.turn.clone() {
    input = input.on_details_turn(move |ordinal| turn(ordinal));
  }
  if let Some((anchor, _)) = anchor {
    input = input.ref_element(anchor);
  }
  let input = if props.fit_content {
    input.width(Dimension::Auto).max_width(super::sizing::FILL_WIDTH)
  } else {
    input.width(super::sizing::FILL_WIDTH)
  };
  Drawn {
    element: input.into(),
    text: shown,
    landed,
  }
}

/// The text a document shows: its input's, with the code of each block of code, and the text of what an app
/// drew in place of each list, where the block stands as one thing. With it, where each of those texts is in it,
/// in the order of the text.
fn shown_text(rich: &RichText) -> (String, Vec<std::ops::Range<usize>>) {
  let mut shown = String::with_capacity(rich.text.len());
  let mut held = Vec::new();
  let mut from = 0;
  let holders = rich
    .objects
    .iter()
    .filter(|object| matches!(object.kind, InlineObjectKind::Code | InlineObjectKind::View));
  for object in holders {
    shown.push_str(&rich.text[from..object.at]);
    held.push(shown.len()..shown.len() + object.source.len());
    shown.push_str(&object.source);
    from = object.range().end;
  }
  shown.push_str(&rich.text[from..]);
  (shown, held)
}

/// The highlights of a document, told in the text it shows, as what draws them takes them: those of the input in
/// its own text, where a block of code and what an app drew are one character, and those of each such thing in
/// the text it holds.
fn split_highlights(
  highlights: &[TextHighlight],
  codes: &[std::ops::Range<usize>],
) -> (Vec<TextHighlight>, Vec<Vec<TextHighlight>>) {
  let object = OBJECT_CHARACTER.len_utf8();
  // Where a byte of the shown text outside the blocks is in the input's.
  let own = |at: usize| {
    at - codes
      .iter()
      .take_while(|code| code.end <= at)
      .map(|code| code.len().saturating_sub(object))
      .sum::<usize>()
      + codes
        .iter()
        .take_while(|code| code.end <= at)
        .map(|code| object.saturating_sub(code.len()))
        .sum::<usize>()
  };
  let (mut text, mut code) = (Vec::new(), vec![Vec::new(); codes.len()]);
  for highlight in highlights {
    let piece = |range: std::ops::Range<usize>| TextHighlight {
      range,
      ..highlight.clone()
    };
    let mut from = highlight.range.start;
    for (index, held) in codes.iter().enumerate() {
      if held.end <= from {
        continue;
      }
      if held.start >= highlight.range.end {
        break;
      }
      if from < held.start {
        text.push(piece(own(from)..own(held.start)));
      }
      let (start, end) = (from.max(held.start), highlight.range.end.min(held.end));
      if start < end {
        code[index].push(piece(start - held.start..end - held.start));
      }
      from = held.end;
    }
    if from < highlight.range.end {
      text.push(piece(own(from)..own(highlight.range.end)));
    }
  }
  (text, code)
}

/// A block of code of a document, as a `CodeBlock` draws it: mounted on its own where the document is, so that
/// it is not built again while it is as it was, and else built in place.
fn code_block(
  props: &MarkdownProps,
  object: &InlineObject,
  ordinal: usize,
  highlights: Vec<TextHighlight>,
  ui: &Theme,
  mount: Option<&dyn super::mounted_code::MountCode>,
) -> Element {
  let language = (!object.label.is_empty()).then(|| object.label.clone());
  let key: Arc<str> = match &language {
    Some(language) => format!("markdown-code:{ordinal}:{language}").into(),
    None => format!("markdown-code:{ordinal}").into(),
  };
  if let Some(mount) = mount {
    return mount.mount_code(
      &key,
      super::mounted_code::MountedCodeProps {
        code: object.source.clone(),
        language,
        selectable: props.selectable,
        highlights: highlights.into(),
        blocks: props.code_block.clone(),
      },
    );
  }
  let mut block = crate::ui::CodeBlock::new(&object.source).key(key).selectable(false);
  if let Some(language) = &language {
    block = block.language(language);
  }
  if let Some(blocks) = &props.code_block {
    block = blocks(
      block,
      &super::MarkdownCode {
        code: &object.source,
        language: language.as_deref(),
      },
    );
  }
  let mut element = block.build(ui);
  if !highlights.is_empty()
    && let Some(node) = super::code_text(&mut element.node, &object.source)
  {
    node.set_text_highlights(highlights);
  }
  if props.selectable {
    element.node.selectable_recursive(true);
  }
  element
}

/// The checkbox state a read-only task's box is in, beside `disabled`.
const TASK_READ_ONLY: &str = "read_only";

/// The box of the `index`-th task of a document, the checkbox's: read only, unless the app takes its change. A
/// read-only box is in the disabled look and in the checkbox's state `read_only`, which a theme's rules can draw
/// apart from a disabled checkbox's; it takes neither the pointer nor the focus, and says whether it is checked.
/// The app is told of a change, and the source is the app's to write it into.
fn task_box(index: usize, checked: bool, words: &str, told: Option<TaskCallback>, ui: &Theme) -> Element {
  let mut checkbox = Checkbox::new(words).label_hidden(true).checked(checked);
  let read_only = told.is_none();
  match told {
    Some(told) => checkbox = checkbox.on_change(move |checked| told(index, checked)),
    None => checkbox = checkbox.disabled(true).state(TASK_READ_ONLY, true),
  }
  let mut element = checkbox.build(ui);
  if read_only {
    NodeUpdate::inert(&mut *element.node, true);
  }
  element
}

/// A picture of a document: the image where the app draws images, or else the box of its place.
#[allow(deprecated)]
fn picture(object: &InlineObject, look: &ThemeMarkdown, base: &TextStyle, ui: &Theme) -> Element {
  #[cfg(all(feature = "image", feature = "http"))]
  {
    let _ = (look, base, ui);
    let mut image = crate::components::Image::from_resource(&object.source).max_width(super::sizing::FILL_WIDTH);
    if let Some(width) = object.width {
      image = image.width(width as f32);
    }
    image.into()
  }
  #[cfg(not(all(feature = "image", feature = "http")))]
  {
    let _ = object;
    let glyph = look.image_caption.apply(base).color;
    let place = Column::new()
      .width(super::sizing::FILL_WIDTH)
      .height(look.image_height)
      .align_items(Alignment::Center)
      .justify(crate::layout::layout_kind::Justify::Center)
      .child(
        crate::ui::Icon::new(icons::IMAGE)
          .size(28.0)
          .build(ui)
          .map_node(|node| node.foreground(glyph)),
      );
    super::apply_column_box(place, &look.image_box, true).into()
  }
}

/// The look of the marks of a sentence, from the theme's Markdown: code, a key and a tag in the boxes the design
/// system draws them in (`ui::InlineCode`, `ui::Kbd`, a secondary `ui::Badge`).
fn text_marks(look: &ThemeMarkdown, ui: &Theme) -> ThemeTextMarks {
  let mark = |style: &MarkdownInlineStyle, fill: Option<&TextHighlight>| {
    let text = &style.text;
    let mut mark = TextMarkStyle {
      font_family: text.font_family.clone(),
      font_size_scale: text.font_size_scale,
      weight: text.weight,
      style: text.style,
      font_features: text.font_features.clone(),
      color: text.color.clone(),
      underline: text.underline.is_some(),
      strikethrough: text.strikethrough.is_some(),
      ..TextMarkStyle::default()
    };
    if let Some(fill) = fill {
      mark.background = Some(fill.color.clone());
      mark.background_radius = fill.radius;
      mark.padding = fill.padding.0.max(0.0);
      mark.border = fill.border.clone();
    }
    mark
  };
  let (code_fill, kbd_fill) = super::mark_fills(ui);
  let tag_fill = super::tag_fill(ui);
  let mut kbd = mark(&look.kbd, kbd_fill.as_ref());
  kbd.height = kbd_fill.as_ref().map(|fill| fill.padding.1);
  let mut tag = mark(&look.tag, tag_fill.as_ref());
  tag.height = tag_fill.as_ref().map(|fill| fill.padding.1);
  let mut code = mark(&look.inline_code, code_fill.as_ref());
  // The box of code in a sentence: a line and a quarter of its type, and its fill's own reach.
  code.height_of_type = Some((1.25, 2.0 * code_fill.as_ref().map_or(0.0, |fill| fill.padding.1)));
  ThemeTextMarks {
    bold: mark(&look.strong, None),
    italic: mark(&look.emphasis, None),
    strikethrough: mark(&look.strikethrough, None),
    underline: TextMarkStyle {
      underline: true,
      ..TextMarkStyle::default()
    },
    link: mark(&look.link, None),
    kbd: Some(kbd),
    // Math in a sentence is in the type of code, in no box.
    math: Some(mark(&look.inline_code, None)),
    // A tag of HTML among words is the words around it.
    source: Some(TextMarkStyle::default()),
    tag: Some(tag),
    box_gap: Some(look.box_gap),
    code,
  }
}

/// How each kind of paragraph of a document is drawn, from the theme's Markdown and the recipes it draws on: a
/// quote's (`ui::Blockquote`), and for a note the callout's numbers.
pub(super) fn paragraph_styles(look: &ThemeMarkdown, ui: &Theme, base: &TextStyle) -> ParagraphStyles {
  let typed = |style: &TextStyle| {
    let mut typed = ParagraphStyle::new()
      .font_size(style.font_size)
      .weight(style.weight)
      .line_height(style.line_height)
      .font_family(style.font_family.clone())
      .color(style.color);
    typed.font_style = Some(style.style);
    typed
  };
  let ink = |style: &MarkdownInlineStyle, fallback: PaletteColor| {
    style.text.color.clone().unwrap_or(TextColor::Palette(fallback))
  };
  let marker = ink(&look.list_marker, PaletteColor::MutedForeground);
  let mut styles = ParagraphStyles::new().gap(look.document_spacing);
  // Headings: the theme's type of each level, with what the Markdown theme says over it.
  for level in 1..=6u8 {
    use crate::markdown::MarkdownHeadingLevel as Level;
    let of = [Level::H1, Level::H2, Level::H3, Level::H4, Level::H5, Level::H6][usize::from(level) - 1];
    let mut heading = typed(&heading_style(look, of, base, ui));
    // A heading of the second level has a line under it.
    if let (2, Some(line)) = (level, look.heading_2_rule.clone()) {
      heading = heading.padding_y(8.0, 6.0);
      heading.rule_under = Some((1.0, line));
    }
    styles = styles.with(ParagraphKind::Heading(level), heading);
  }
  // Lists: a bullet at the end of its room, a number set at the end of its own, a task's box.
  let bullet = ParagraphStyle::new()
    .indent(look.unordered_list_marker_width + look.bullet_gap)
    .item_gap(look.list_item_spacing)
    .marker(ParagraphMarker::Dot {
      size: look.bullet_size,
      gap: look.bullet_gap,
      color: marker.clone(),
    });
  let ordered = ParagraphStyle::new()
    .indent(look.ordered_list_marker_width + look.list_marker_gap)
    .item_gap(look.list_item_spacing)
    .marker(ParagraphMarker::Number {
      gap: look.list_marker_gap,
      color: marker.clone(),
    });
  let task = look.task.apply(base);
  let check = |style: ParagraphStyle| {
    style
      .indent(TASK_BOX + look.bullet_gap)
      .item_gap(look.task_item_spacing)
      .marker(ParagraphMarker::Check {
        size: TASK_BOX,
        gap: look.bullet_gap,
        radius: 4.0,
        edge_width: 1.0,
        edge: TextColor::Palette(PaletteColor::Input),
        fill: TextColor::Palette(PaletteColor::Primary),
        tick: TextColor::Palette(PaletteColor::PrimaryForeground),
        icon: ui.icon(icons::CHECK),
      })
  };
  let mut unchecked = ParagraphStyle::new();
  if task != *base {
    unchecked = typed(&task);
  }
  let checked = typed(&look.task_done.apply(&task));
  // A quote: the recipe's label for its type, its bar and its room.
  let quote = ui.resolve::<Blockquote>(&Case::new().state(BlockquoteState::Body, true), None);
  let (root, label) = (quote.part(BlockquotePart::Root), quote.part(BlockquotePart::Label));
  let mut said = label.rest().text.resolve(ui);
  said.color = match label.rest().foreground {
    Some(TextColor::Color(color)) => color,
    Some(TextColor::Palette(role)) => ui.palette_color(role),
    None => base.color,
  };
  let room = |value: &Option<crate::node::spacing_value::SpacingValue>| {
    value.as_ref().map_or(0.0, |value| value.resolve(&ui.spacing(), 0.0))
  };
  let rest = root.rest();
  let (bar_width, bar_color) = match &rest.start_line {
    Some(line) => (
      line.width.resolve(&ui.border_sizes()),
      match &line.color {
        crate::node::BackgroundColor::Palette(role) => TextColor::Palette(role.clone()),
        crate::node::BackgroundColor::Color(color) => TextColor::Color(*color),
        _ => TextColor::Palette(PaletteColor::Border),
      },
    ),
    None => (0.0, TextColor::Palette(PaletteColor::Border)),
  };
  let quote_y = room(&rest.padding_y);
  let quoted = typed(&said)
    .indent(room(&rest.padding_start))
    .padding_y(quote_y, quote_y)
    .item_gap(room(&rest.gap))
    .marker(ParagraphMarker::Bar {
      width: bar_width,
      color: bar_color,
    });
  // A note: a callout with a bar, its icon and its title in the tone of its sort.
  let locale = crate::ui::current_locale();
  let words = &locale.editing;
  let held = |base: &TextStyle| {
    let mut held = base.clone();
    held.font_size *= 14.0 / 15.0;
    held.line_height = 1.5;
    held
  };
  for sort in NoteKind::ALL {
    let (variant, icon, title) = match sort {
      NoteKind::Note => (AlertVariant::Info, icons::INFO, &words.note),
      NoteKind::Tip => (AlertVariant::Success, icons::LIGHTBULB, &words.tip),
      NoteKind::Important => (AlertVariant::Neutral, icons::MEGAPHONE, &words.important),
      NoteKind::Warning => (AlertVariant::Warning, icons::WARNING, &words.warning),
      NoteKind::Caution => (AlertVariant::Destructive, icons::ALERT_OCTAGON, &words.caution),
    };
    let text = held(base);
    // The title is in the theme's body type at 14, as a rich text editor's note says it.
    let titled = ui.typography_style(crate::app::theme::TypographyStyle::Body);
    let line = (14.0 * titled.line_height).max(NOTE_ICON);
    let mut header = ParagraphHeader::new(NOTE_PADDING.1 + line + 4.0, NOTE_PADDING.0)
      .font_family(titled.font_family.clone())
      .font_size(14.0)
      .weight(FontWeight::SemiBold)
      .color(TextColor::Palette(variant.accent()))
      .title(title.clone())
      .padding_y(NOTE_PADDING.1, 4.0);
    if let Some(icon) = ui.icon(icon) {
      header = header.icon(icon, NOTE_ICON, 8.0);
    }
    let note = typed(&text)
      .indent(NOTE_PADDING.0)
      .indent_end(NOTE_PADDING.0)
      .padding_y(0.0, NOTE_PADDING.1)
      .item_gap(8.0)
      .background(TextColor::Palette(variant.tint()), 8.0)
      .marker(ParagraphMarker::Bar {
        width: 3.0,
        color: TextColor::Palette(variant.accent()),
      })
      .header(header);
    styles = styles.with(ParagraphKind::Note(sort), note);
  }
  // A `<details>` block: its summary with its chevron, and what it holds in its room, one edge round both.
  let summary_box = &look.details_summary_box;
  let px = |value: crate::node::spacing_value::SpacingValue| value.resolve(&ui.spacing(), 0.0);
  let (pad_x, pad_y) = summary_box
    .padding
    .map_or((12.0, 10.0), |padding| (px(padding.left), px(padding.top)));
  let summary_text = look.details_summary.apply(base);
  let mut summary = typed(&summary_text)
    .indent(pad_x + CHEVRON + 8.0)
    .padding_y(pad_y, pad_y);
  if let Some(fill) = summary_box.background.clone() {
    summary = summary.background(fill, look.details_box.radius.unwrap_or(0.0));
  }
  summary.background_radius = look.details_box.radius.unwrap_or(0.0);
  if let (Some(width), Some(color)) = (look.details_box.border_width, look.details_box.border_color.clone()) {
    summary = summary.edge(width, color);
  }
  if let (Some(open), Some(closed)) = (ui.icon(icons::CHEVRON_DOWN), ui.icon(icons::CHEVRON_RIGHT)) {
    summary = summary.marker(fold(open, closed, TextColor::Color(summary_text.color)));
  }
  let padding = look.details_padding;
  let detail = typed(&held(base))
    .indent(px(padding.left))
    .indent_end(px(padding.right))
    .padding_y(px(padding.top), px(padding.bottom))
    .item_gap(look.nested_block_spacing);
  // A footnote: its number, or its label, before its text.
  let footnote = typed(&look.footnote.apply(base))
    .indent(FOOTNOTE_ROOM)
    .marker(ParagraphMarker::Mark {
      gap: 6.0,
      color: ink(&look.footnote, PaletteColor::MutedForeground),
    });
  // A table: its head on its fill, its cells in the mono face, a line between two and round it.
  let cell = |text: &MarkdownInlineStyle, cell: &crate::app::theme::MarkdownBlockStyle| {
    let (across, above) = cell
      .padding
      .map_or((12.0, 8.0), |padding| (px(padding.left), px(padding.top)));
    let mut style = typed(&text.apply(base)).indent(across).padding_y(above, 0.0);
    style.line_height = Some(base.line_height);
    if let Some(fill) = cell.background.clone() {
      style = style.background(fill, 0.0);
    }
    style.background_radius = look.table_box.radius.unwrap_or(0.0);
    style
  };
  let mut body_cell = cell(&look.table_cell, &look.table_cell_box);
  if let Some(line) = super::table_line_color(look) {
    body_cell = body_cell.edge(look.table_box.border_width.unwrap_or(1.0), line);
  }
  // A theme that gives the cells of a table's body a fill has it on every row; else every other row is striped.
  styles.stripe = look
    .table_stripe
    .clone()
    .filter(|_| look.table_cell_box.background.is_none());
  let rule = look
    .rule
    .background
    .clone()
    .unwrap_or(TextColor::Palette(PaletteColor::Border));
  // A short line over the footnotes at the end of the document.
  styles.footnotes_rule = Some((1.0, rule.clone(), look.footnotes_rule_width, 8.0));
  styles
    .column_min_width(look.table_cell_min_width.min(40.0))
    .with(ParagraphKind::cell(0, false), body_cell)
    .with(
      ParagraphKind::cell(0, true),
      cell(&look.table_header, &look.table_header_box),
    )
    .with(ParagraphKind::bullet(), bullet)
    .with(ParagraphKind::ordered(), ordered)
    .with(ParagraphKind::checklist(false), check(unchecked))
    .with(ParagraphKind::checklist(true), check(checked))
    .with(ParagraphKind::Quote, quoted)
    .with(ParagraphKind::Summary { open: false }, summary)
    .with(ParagraphKind::Detail, detail)
    .with(ParagraphKind::footnote("1"), footnote)
    .with(
      ParagraphKind::Divider,
      ParagraphStyle::new().marker(ParagraphMarker::Rule {
        thickness: 1.0,
        color: rule,
      }),
    )
}

fn fold(open: IconGlyph, closed: IconGlyph, color: TextColor) -> ParagraphMarker {
  ParagraphMarker::Fold {
    size: CHEVRON,
    gap: 8.0,
    color,
    open,
    closed,
  }
}

/// Back from a footnote to where the text first refers to it: what a jump is told with the footnote's label.
pub(super) const REFERENCE_LINK: &str = "#fnref:";

/// The side of a task's box, the checkbox's.
const TASK_BOX: f32 = 16.0;
/// The side of the chevron of a summary.
const CHEVRON: f32 = 16.0;
/// The side of a note's icon.
const NOTE_ICON: f32 = 16.0;
/// The room round what a note holds: across, and above and under.
const NOTE_PADDING: (f32, f32) = (14.0, 12.0);
/// The room before a footnote's text, for its number.
const FOOTNOTE_ROOM: f32 = 24.0;

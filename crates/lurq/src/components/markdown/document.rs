//! A document drawn by the engine of a text input: its source read into a [`RichText`], its looks those of the
//! `RichTextEditor` recipe ([`DocumentLook`]), and the whole a [`TextInput`] that is a document
//! ([`TextInput::document`]). The same engine and the same looks a rich text editor types in, so that a document
//! is laid out and drawn read as it is edited.

use std::{
  cell::{Cell, RefCell},
  collections::{HashMap, HashSet},
  sync::Arc,
};

use parking_lot::Mutex;

use super::{LinkTooltip, MarkdownLink, MarkdownProps, TaskCallback, TooltipHover};
use crate::{
  app::theme::{MarkdownInlineStyle, PaletteColor, TextMarkStyle, Theme, ThemeMarkdown, ThemeTextMarks},
  components::{
    Button, Column, InlineObject, InlineObjectKind, OBJECT_CHARACTER, ParagraphKind, ParagraphMarker, ParagraphStyles,
    RichText, StyledSpan, Text, TextInput,
    styled_text::{Counts, FOOTNOTE_LINK, InputLinks, ListRead, Shown, ShownWith, paragraph_ranges},
  },
  core::Signal,
  layout::{Alignment, text_style::TextStyle},
  markdown::{MarkdownBlock, MarkdownDocument},
  node::{Element, NodeUpdate, Outline, dimension::Dimension, text_highlight::TextHighlight},
  ui::{
    Name, Recipe, ResolvedRecipe, icons,
    rich_text_editor::{DocumentLook, document_recipe},
  },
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
  /// The type of its text.
  pub(super) style: TextStyle,
}

/// What the parts of one document are drawn with: the document itself, and what an app's list view draws of
/// its lists ([`MarkdownList`](super::MarkdownList)), each a document of some of its blocks.
pub(super) struct Scene<'a> {
  pub(super) props: &'a MarkdownProps,
  pub(super) ui: &'a Theme,
  /// The theme's Markdown, its colors resolved: what the recipe has no part for (a link's states and its
  /// tooltip, a key, a tag, a picture's place and caption, the rule over the footnotes).
  pub(super) look: &'a ThemeMarkdown,
  /// The `RichTextEditor` recipe as the document is drawn: read only, in the states and under the rules the app
  /// gave the document. Its looks are this recipe's, as an editor's are.
  recipe: ResolvedRecipe,
  /// The type of the document's text: the recipe's.
  pub(super) text: TextStyle,
  states: &'a [Name],
  rules: Option<&'a Recipe>,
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
/// says they are, by their place among the document's. `drawn_in` is the `RichTextEditor` recipe as an editor
/// that shows the document resolved it: the document's own otherwise, read only, in the states and under the
/// rules of its props.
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
  drawn_in: Option<ResolvedRecipe>,
) -> Drawn {
  let numbers = super::footnote_numbers(document);
  // The document's text is the recipe's, or the type the app gave the document over it.
  let styled = (props.style != TextStyle::default() && drawn_in.is_none()).then_some(&props.style);
  let rules = props.rules.as_deref();
  let recipe = drawn_in.unwrap_or_else(|| document_recipe(ui, &props.states, rules, styled));
  let mut text = DocumentLook {
    recipe: &recipe,
    code_bar_label: None,
  }
  .text();
  // What a part of a recipe does not say of a type (its features, how it is aligned) is the app's.
  if let Some(style) = styled {
    text = TextStyle {
      color: text.color,
      ..style.clone()
    };
  }
  let scene = Scene {
    props,
    ui,
    look,
    recipe,
    text: text.clone(),
    states: &props.states,
    rules,
    follow: &follow,
    numbers: &numbers,
    mount,
    turned,
    counts: Cell::default(),
  };
  build(&scene, &document.blocks, &text, held, 0, Some(anchor))
}

/// The text `document` shows, which its highlights index: what [`draw`] gives of it, with nothing drawn. A list
/// an app draws itself is in it as the document's own.
pub(super) fn shown_words(document: &MarkdownDocument) -> String {
  let numbers = super::footnote_numbers(document);
  let Shown { rich, .. } = RichText::shown(
    &document.blocks,
    ShownWith {
      numbers: &numbers,
      turned: &[],
      counts: Counts::default(),
      on_list: None,
    },
  );
  shown_text(&rich).0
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
  // The way back from a footnote: the arrow, 12 in the document's type, which a footnote is in.
  let back = ui
    .icon(icons::ENTER)
    .filter(|_| whole.is_some() && follow.jumps)
    .map(|icon| {
      let mut style = MarkdownInlineStyle::default();
      style.text.font_family = Some(icon.family.clone());
      style.text.font_size_scale = Some(12.0 / base.font_size.max(1.0));
      super::presented::Back {
        numbers,
        glyph: icon.glyph,
        style,
      }
    });
  let presented = super::presented::present(read, &links, props.link_presentation.as_ref(), look, back.as_ref());
  let rich = &presented.rich;
  held.set(rich);
  // The looks are the recipe's: the document's own, or one in the type these blocks were given.
  let own;
  let recipe = if *base == scene.text {
    &scene.recipe
  } else {
    own = document_recipe(ui, scene.states, scene.rules, Some(base));
    &own
  };
  let drawn = DocumentLook {
    recipe,
    code_bar_label: None,
  };
  let styles = shown_styles(drawn.paragraph_styles(), look);
  let ranges = paragraph_ranges(&rich.text);
  let is_whole = whole.is_some();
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
  let caption = look.image_caption.apply(base);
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
      // A picture is drawn as an editor draws it, unless what shows the document draws it another way.
      let picture = match &props.picture {
        Some(draw) => draw(object),
        None => crate::ui::rich_text_editor::picture_of(object),
      };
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
            task_box(index, checked, &words, props.on_task_change.clone()),
          )
        })
        .collect(),
    )
    .text_marks(shown_marks(drawn.text_marks()))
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
  match props.reader.clone().filter(|_| is_whole) {
    // The controller of an editor that shows the document: bound to its input, which takes no change of it.
    Some(reader) => {
      input = input
        .controller(reader)
        .on_input(|event: crate::app::events::TextInputEvent| event.prevent_default());
    }
    None => {
      if let Some((anchor, _)) = anchor {
        input = input.ref_element(anchor);
      }
    }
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
    style: base.clone(),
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

/// What stands over the box of the `index`-th task of a document, which the paragraph draws as an editor draws
/// it: a checkbox to the keyboard and to what reads the tree, called by the task's words. Where the app takes a
/// task's change it is a stop of Tab that a press and Space turn, and the app is told, which writes the change
/// into its source; else it takes neither the pointer nor the focus, and says whether the task is done.
fn task_box(index: usize, checked: bool, words: &str, told: Option<TaskCallback>) -> Element {
  let mut over = Button::empty()
    .describe("a11y_role", "checkbox")
    .describe("a11y_checked", if checked { "true" } else { "false" })
    .describe("a11y_name", Arc::<str>::from(words));
  match told {
    Some(told) => {
      over = over
        .tab_index(0)
        .cursor(crate::node::CursorIcon::Pointer)
        .focus_visible(|style| style.outline(Outline::new(2.0, PaletteColor::Ring).offset(1.0)))
        .on_click(move |_| told(index, !checked));
      over.into()
    }
    None => {
      let mut element: Element = over.describe("a11y_readonly", "true").into();
      NodeUpdate::inert(&mut *element.node, true);
      element
    }
  }
}

/// The marks of a document that is read, from those an editor types in: a tag of HTML among words, which an
/// editor shows as it is written, is the words around it.
fn shown_marks(mut marks: ThemeTextMarks) -> ThemeTextMarks {
  marks.source = Some(TextMarkStyle::default());
  marks
}

/// The looks of a document that is read, from those an editor types in: a footnote stands after its number or
/// its label as it is told, and a short line stands over the footnotes at the end, in the color of a divider's
/// and as wide as the theme's Markdown says.
fn shown_styles(mut styles: ParagraphStyles, look: &ThemeMarkdown) -> ParagraphStyles {
  if let ParagraphMarker::Label { gap, color } = styles.footnote.marker.clone() {
    styles.footnote.marker = ParagraphMarker::Mark { gap, color };
  }
  let line = match &styles.divider.marker {
    ParagraphMarker::Rule { color, .. } => color.clone(),
    _ => PaletteColor::Border.into(),
  };
  styles.footnotes_rule = Some((1.0, line, look.footnotes_rule_width, 8.0));
  styles
}

/// Back from a footnote to where the text first refers to it: what a jump is told with the footnote's label.
pub(super) const REFERENCE_LINK: &str = "#fnref:";

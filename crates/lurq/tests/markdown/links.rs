//! Markdown links: how the app presents them, underlines, trailing runs, and
//! that a paragraph with links stays one text.

use std::sync::{Arc, Mutex};

use lurq::{
  app::{
    App, Tree,
    component::Component,
    ctx::Ctx,
    theme::{MarkdownInlineStyle, MarkdownLinkState},
  },
  components::{Markdown, MarkdownLink, MarkdownLinkPresentation, MarkdownProps, MarkdownRun},
  core::ElementRect,
  layout::{
    quad::{Quad, QuadContent, RichTextSpan},
    text_style::TextUnderline,
  },
  node::{Element, color::Color},
};

use crate::support::TestSurface;

pub(super) struct MarkdownRoot;

impl Component for MarkdownRoot {
  type Props = MarkdownProps;

  fn create(_ctx: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    Markdown::mount(ctx, ctx.props::<Self::Props>().clone())
  }
}

pub(super) fn mount(props: MarkdownProps) -> (App, Tree) {
  let mut app = App::new();
  let mut tree = Tree::new();
  tree.mount_root::<MarkdownRoot>(&mut app, props);
  tree.pass(&mut app, &TestSurface);
  (app, tree)
}

pub(super) fn pass(app: &mut App, tree: &mut Tree) {
  tree.request_redraw();
  tree.pass(app, &TestSurface);
}

pub(super) fn quads(tree: &Tree) -> Vec<Quad> {
  crate::markdown::as_rich(tree.resolve_quads(tree.last_layout().expect("a layout")))
}

/// The text a document lays out, with what it puts into it: the marks round a link, the joiners in it and the
/// runs after it. What a test of those reads.
pub(super) fn laid_out_text(tree: &Tree) -> String {
  tree
    .resolve_quads(tree.last_layout().expect("a layout"))
    .iter()
    .filter_map(|quad| match &quad.content {
      QuadContent::DecoratedInput { layout, .. } => Some(layout.text().to_owned()),
      _ => None,
    })
    .collect()
}

pub(super) fn rich_text_quads(quads: &[Quad]) -> Vec<&Vec<RichTextSpan>> {
  quads
    .iter()
    .filter_map(|quad| match &quad.content {
      QuadContent::RichText { spans, .. } => Some(spans),
      _ => None,
    })
    .collect()
}

pub(super) fn span(spans: &[RichTextSpan], text: &str) -> RichTextSpan {
  shown(spans)
    .into_iter()
    .find(|span| span.text == text)
    .unwrap_or_else(|| panic!("no span {text:?} in {:?}", texts(spans)))
}

/// The spans' texts as `shown` gives them.
pub(super) fn texts(spans: &[RichTextSpan]) -> Vec<String> {
  shown(spans).into_iter().map(|span| span.text).collect()
}

/// The spans without the invisible marks lurq puts around a link, its words and its trailing runs, and without
/// the word joiners inside them. A document is one text, so a mark stands in the run of the words beside it.
fn shown(spans: &[RichTextSpan]) -> Vec<RichTextSpan> {
  let is_mark = |ch: char| matches!(ch, '\u{200E}' | '\u{200F}' | '\u{2060}' | '\u{2066}'..='\u{2069}');
  spans
    .iter()
    .filter_map(|span| {
      let text: String = span.text.chars().filter(|ch| !is_mark(*ch)).collect();
      (!text.is_empty()).then(|| RichTextSpan {
        text,
        style: span.style.clone(),
      })
    })
    .collect()
}

pub(super) fn rects_of(quads: &[Quad], color: Color) -> Vec<&Quad> {
  quads
    .iter()
    .filter(|quad| matches!(quad.content, QuadContent::Rect { color: rect_color, .. } if rect_color == color))
    .collect()
}

/// The bounds of the element whose own text is `text` (a link node, a document of one paragraph), or else where a
/// document draws those words ([`words_of`]).
pub(super) fn bounds_of(tree: &mut Tree, text: &str) -> ElementRect {
  if let Some(element) = tree.find_element(|element| element.text_content() == Some(text)) {
    return element.bounds();
  }
  words_of(tree, text).unwrap_or_else(|| panic!("no element with text {text:?}"))
}

pub(super) fn has_element_with_text(tree: &mut Tree, text: &str) -> bool {
  tree
    .find_element(|element| element.text_content() == Some(text))
    .is_some()
    || words_of(tree, text).is_some()
}

/// Where a document draws the words `text`: a paragraph of it that says them and no more (a line of a paragraph,
/// an item of a list, a cell of a table), or else what it draws beside its text in those words (the number of an
/// item, the name of a note). A document is one text laid out by the engine of a text input, so its paragraphs
/// are no nodes of their own. None for a paragraph that is folded away.
pub(super) fn words_of(tree: &Tree, text: &str) -> Option<ElementRect> {
  // What a document puts into its text and does not say: the marks round a link, the joiners in it, and the
  // arrow after a footnote, a glyph of the icons' face after a space.
  let is_shown =
    |ch: char| matches!(ch, '\u{200E}' | '\u{200F}' | '\u{2060}' | '\u{2066}'..='\u{2069}' | '\u{e000}'..='\u{f8ff}');
  let quads = tree.resolve_quads(tree.last_layout()?);
  quads.iter().find_map(|quad| {
    let QuadContent::DecoratedInput { layout, .. } = &quad.content else {
      return None;
    };
    let mut from = 0;
    let said = layout.text().split('\n').find_map(|line| {
      let range = from..from + line.len();
      from = range.end + 1;
      let said: String = line.chars().filter(|ch| !is_shown(*ch)).collect();
      if said.trim_end() != text {
        return None;
      }
      // The words alone where the line holds them whole: not what the document shows after them.
      let words = match line.find(text) {
        Some(at) => range.start + at..range.start + at + text.len(),
        None => range,
      };
      layout.range_box(words)
    });
    let [x, y, width, height] = said.or_else(|| {
      layout
        .labels()
        .into_iter()
        .find(|(label, ..)| label == text)
        .map(|(.., drawn)| drawn)
    })?;
    Some(ElementRect {
      x: quad.x + x,
      y: quad.y + y,
      relative_x: x,
      relative_y: y,
      width,
      height,
    })
  })
}

/// The type the words `text` are drawn in by a document: those of a run of it, or of what it draws beside its
/// text (the number of an item, the name of a note).
pub(super) fn type_of(tree: &Tree, text: &str) -> Option<lurq::layout::text_style::TextStyle> {
  let quads = tree.resolve_quads(tree.last_layout()?);
  quads.iter().find_map(|quad| match &quad.content {
    QuadContent::Text { text: words, style, .. } if words == text => Some(style.clone()),
    // A run may end with the space the document puts before what it shows after it.
    QuadContent::DecoratedInput { layout, .. } => quad
      .content
      .rich_spans()?
      .into_iter()
      .find(|span| span.text == text || span.text.strip_suffix(' ') == Some(text))
      .map(|span| span.style)
      .or_else(|| {
        layout
          .labels()
          .into_iter()
          .find(|(label, ..)| label == text)
          .map(|(_, style, _)| style)
      }),
    content => content
      .rich_spans()?
      .into_iter()
      .find(|span| span.text == text)
      .map(|span| span.style),
  })
}

pub(super) fn colored(color: &str) -> MarkdownInlineStyle {
  let mut style = MarkdownInlineStyle::default();
  style.text.color = Some(Color::from_hex(color).into());
  style
}

pub(super) fn underlined(color: &str, underline: &str) -> MarkdownInlineStyle {
  let mut style = colored(color);
  style.text.underline = Some(TextUnderline::new().color(Color::from_hex(underline)).thickness(1.0));
  style
}

/// A link to the app (`orchester:`), one to the web (`https:`) and any other.
fn present_by_kind(link: &MarkdownLink) -> MarkdownLinkPresentation {
  let destination = link.destination();
  if destination.starts_with("orchester:") {
    MarkdownLinkPresentation::link().style(underlined("#aa0000", "#aa0001"))
  } else if let Some(rest) = destination.strip_prefix("https://") {
    let host = rest.split('/').next().unwrap_or_default().to_owned();
    MarkdownLinkPresentation::link()
      .style(colored("#00aa00"))
      .trailing([MarkdownRun::new(format!("\u{a0}{host}"), colored("#777777"))])
  } else {
    MarkdownLinkPresentation::text().trailing([MarkdownRun::new(format!(" ({destination})"), colored("#555555"))])
  }
}

#[test]
fn markdown_link_presentation_styles_each_link_by_its_destination() {
  let (_app, mut tree) = mount(
    MarkdownProps::new(
      "See [task](orchester:/tasks/1), [PR 42](https://github.com/acme/pull/42) and [mail](mailto:a@b.c).",
    )
    .link_presentation(present_by_kind)
    .width(600.0),
  );

  let quads = quads(&tree);
  let paragraphs = rich_text_quads(&quads);
  assert_eq!(paragraphs.len(), 1, "the paragraph stays one rich text");
  let spans = paragraphs[0];
  assert_eq!(
    texts(spans),
    vec![
      "See ",
      "task",
      ", ",
      "PR 42",
      "\u{a0}github.com",
      " and ",
      "mail",
      " (mailto:a@b.c)",
      "."
    ]
  );
  assert_eq!(span(spans, "task").style.color, Color::from_hex("#aa0000"));
  assert_eq!(
    rects_of(&quads, Color::from_hex("#aa0001")).len(),
    1,
    "the line under the link is in the color its style gives it"
  );
  assert_eq!(span(spans, "PR 42").style.color, Color::from_hex("#00aa00"));
  assert_eq!(span(spans, "PR 42").style.underline, None);
  assert_eq!(span(spans, "\u{a0}github.com").style.color, Color::from_hex("#777777"));
  assert_eq!(
    span(spans, "mail").style.color,
    span(spans, "See ").style.color,
    "a link shown as text is the text around it"
  );
  assert_eq!(span(spans, " (mailto:a@b.c)").style.color, Color::from_hex("#555555"));

  assert!(has_element_with_text(&mut tree, "task"));
  assert!(has_element_with_text(&mut tree, "PR 42"));
  assert!(
    !has_element_with_text(&mut tree, "mail"),
    "a link shown as text is no link node: nothing to press or focus"
  );
}

#[test]
fn markdown_without_presentation_draws_links_in_the_themes_mark_of_a_link() {
  use lurq::app::theme::{TextMarkStyle, ThemeTextMarks};
  let mut app = App::new();
  app.theme().set_text_marks(ThemeTextMarks {
    link: TextMarkStyle {
      color: Some(Color::from_hex("#123456").into()),
      underline: true,
      ..TextMarkStyle::default()
    },
    ..ThemeTextMarks::default()
  });
  let mut tree = Tree::new();
  tree.mount_root::<MarkdownRoot>(&mut app, MarkdownProps::new("Read [the docs](/docs) now.").width(400.0));
  tree.pass(&mut app, &TestSurface);

  let quads = quads(&tree);
  let spans = rich_text_quads(&quads)[0];
  assert_eq!(texts(spans), vec!["Read ", "the docs", " now."]);
  assert_eq!(span(spans, "the docs").style.color, Color::from_hex("#123456"));
  assert_eq!(
    rects_of(&quads, Color::from_hex("#123456")).len(),
    1,
    "the mark's underline is drawn, in the link's color"
  );
}

#[test]
fn markdown_underline_is_drawn_under_every_line_of_a_wrapped_link() {
  let (_app, mut tree) = mount(
    MarkdownProps::new("Intro [a link label long enough to wrap over several lines](orchester:/a) end.")
      .link_presentation(present_by_kind)
      .width(150.0),
  );

  let quads = quads(&tree);
  let paragraph = quads
    .iter()
    .find(|quad| matches!(quad.content, QuadContent::RichText { .. }))
    .expect("the paragraph");
  let underlines = rects_of(&quads, Color::from_hex("#aa0001"));
  assert!(
    underlines.len() >= 2,
    "one underline per laid-out line: {}",
    underlines.len()
  );
  let mut lines = underlines.iter().map(|quad| quad.y.round() as i32).collect::<Vec<_>>();
  lines.dedup();
  assert_eq!(lines.len(), underlines.len(), "each underline is on its own line");
  for underline in &underlines {
    assert_eq!(underline.height, 1.0, "the thickness the style sets");
    assert!(underline.width > 0.0);
    assert!(underline.x >= paragraph.x - 0.5 && underline.x + underline.width <= paragraph.x + 150.5);
    assert!(underline.y > paragraph.y && underline.y < paragraph.y + paragraph.height);
  }
  // The underline sits under the words: below the top of the link's first
  // line and within it.
  let link = bounds_of(&mut tree, "a link label long enough to wrap over several lines");
  let first = underlines.iter().map(|quad| quad.y).fold(f32::INFINITY, f32::min);
  assert!(
    first > link.y + link.height * 0.5 && first < link.y + link.height,
    "{first} in {link:?}"
  );
}

#[test]
fn markdown_trailing_runs_follow_the_link_and_take_its_press() {
  let clicked = Arc::new(Mutex::new(Vec::new()));
  let (_app, mut tree) = mount(
    MarkdownProps::new("Open [PR 42](https://github.com/acme/pull/42) to review.")
      .link_presentation(present_by_kind)
      .on_link_select({
        let clicked = clicked.clone();
        move |link| clicked.lock().unwrap().push(link.destination().to_owned())
      })
      .width(600.0),
  );

  let link = bounds_of(&mut tree, "PR 42");
  // Past the words, on the host after them.
  let host_x = link.x + link.width + 20.0;
  crate::support::pointer_click(
    &mut tree,
    host_x,
    link.y + link.height * 0.5,
    lurq::app::events::MouseButton::Left,
  );
  assert_eq!(
    *clicked.lock().unwrap(),
    vec!["https://github.com/acme/pull/42".to_owned()]
  );

  // Well past the host, on the text after the link: nothing.
  crate::support::pointer_click(
    &mut tree,
    host_x + 120.0,
    link.y + link.height * 0.5,
    lurq::app::events::MouseButton::Left,
  );
  assert_eq!(clicked.lock().unwrap().len(), 1);
}

#[test]
fn markdown_presentation_sees_the_destination_the_click_follows() {
  let presented = Arc::new(Mutex::new(Vec::new()));
  let clicked = Arc::new(Mutex::new(Vec::new()));
  let source = "A [reference][docs], an <https://auto.example/x> and [inline](/inline \"Title\").\n\n\
                [docs]: https://docs.example/guide";
  let (_app, mut tree) = mount(
    MarkdownProps::new(source)
      .link_presentation({
        let presented = presented.clone();
        move |link| {
          presented
            .lock()
            .unwrap()
            .push((link.index(), link.destination().to_owned(), link.text().to_owned()));
          MarkdownLinkPresentation::link().trailing([MarkdownRun::plain(format!(" <{}>", link.destination()))])
        }
      })
      .on_link_select({
        let clicked = clicked.clone();
        move |link| {
          clicked
            .lock()
            .unwrap()
            .push((link.index(), link.destination().to_owned(), link.text().to_owned()))
        }
      })
      .width(800.0),
  );

  for text in ["reference", "https://auto.example/x", "inline"] {
    let bounds = bounds_of(&mut tree, text);
    crate::support::pointer_click(
      &mut tree,
      bounds.x + 2.0,
      bounds.y + bounds.height * 0.5,
      lurq::app::events::MouseButton::Left,
    );
  }
  let presented = presented.lock().unwrap().clone();
  assert_eq!(
    presented,
    vec![
      (0, "https://docs.example/guide".to_owned(), "reference".to_owned()),
      (
        1,
        "https://auto.example/x".to_owned(),
        "https://auto.example/x".to_owned()
      ),
      (2, "/inline".to_owned(), "inline".to_owned()),
    ]
  );
  assert_eq!(
    *clicked.lock().unwrap(),
    presented,
    "each press follows the link it showed"
  );
  let quads = quads(&tree);
  let spans = rich_text_quads(&quads)[0];
  assert!(texts(spans).iter().any(|text| text == " <https://docs.example/guide>"));
}

#[test]
fn markdown_hover_state_recolors_words_trailing_runs_and_fills() {
  let hovered = MarkdownLinkState::new()
    .color(Color::from_hex("#0000ee"))
    .background(Color::from_hex("#eeeeee"))
    .trailing_color(Color::from_hex("#333333"));
  let (mut app, mut tree) = mount(
    MarkdownProps::new("Open [PR 42](https://github.com/acme/pull/42) now.")
      .link_presentation(move |link| present_by_kind(link).hovered(hovered.clone()))
      .width(600.0),
  );

  let link = bounds_of(&mut tree, "PR 42");
  let at_rest = quads(&tree);
  assert!(rects_of(&at_rest, Color::from_hex("#eeeeee")).is_empty());

  tree.mouse_move(link.x + link.width * 0.5, link.y + link.height * 0.5);
  pass(&mut app, &mut tree);
  let hovered_quads = quads(&tree);
  let spans = rich_text_quads(&hovered_quads)[0];
  assert_eq!(span(spans, "PR 42").style.color, Color::from_hex("#0000ee"));
  assert_eq!(span(spans, "\u{a0}github.com").style.color, Color::from_hex("#333333"));
  // Text that names no color: the theme's foreground.
  assert_eq!(span(spans, "Open ").style.color, Color::from_hex("#09090b"));
  let fills = rects_of(&hovered_quads, Color::from_hex("#eeeeee"));
  assert_eq!(fills.len(), 1);
  let fill = fills[0];
  assert!((fill.x - link.x).abs() < 0.5 && (fill.width - link.width).abs() < 0.5);
  let fill_order = hovered_quads.iter().position(|quad| std::ptr::eq(quad, fill)).unwrap();
  let text_order = hovered_quads
    .iter()
    .position(|quad| matches!(quad.content, QuadContent::RichText { .. }))
    .unwrap();
  assert!(fill_order < text_order, "the fill is under the words");
  assert_eq!(tree.cursor(), lurq::node::CursorIcon::Pointer);

  tree.mouse_move(link.x + link.width + 300.0, link.y + link.height * 0.5);
  pass(&mut app, &mut tree);
  let after = quads(&tree);
  assert!(rects_of(&after, Color::from_hex("#eeeeee")).is_empty());
  assert_eq!(
    span(rich_text_quads(&after)[0], "PR 42").style.color,
    Color::from_hex("#00aa00")
  );
}

#[test]
fn markdown_link_types_debug_without_their_styles() {
  let presentation = MarkdownLinkPresentation::link()
    .trailing([MarkdownRun::plain(" host")])
    .tooltip("Opens it");
  let debug = format!("{presentation:?}");
  assert!(debug.contains("MarkdownLinkPresentation") && debug.contains(" host") && debug.contains("Opens it"));
  let listed = Arc::new(Mutex::new(String::new()));
  let _ = mount(
    MarkdownProps::new("1. one\n2. two")
      .list_view({
        let listed = listed.clone();
        move |list| {
          *listed.lock().unwrap() = format!("{list:?}");
          None
        }
      })
      .width(300.0),
  );
  let listed = listed.lock().unwrap().clone();
  assert!(
    listed.starts_with("MarkdownList") && listed.contains("ordered: true"),
    "{listed}"
  );
}

#[test]
fn markdown_paragraph_text_content_leaves_out_isolate_marks_and_trailing_runs() {
  let (_app, mut tree) = mount(
    MarkdownProps::new("Open [PR 42](https://github.com/acme/pull/42) now.")
      .link_presentation(present_by_kind)
      .width(600.0),
  );
  assert!(
    has_element_with_text(&mut tree, "Open PR 42 now."),
    "the paragraph's text content is its text"
  );
  let marked = tree.find_element(|element| {
    element
      .text_content()
      .is_some_and(|text| text.contains(['\u{2066}', '\u{2068}', '\u{2069}']) || text.contains("github.com"))
  });
  assert!(marked.is_none(), "no element's text holds the marks or the host");
}

#[test]
fn markdown_paragraph_with_a_thousand_links_has_its_text_as_content() {
  const LINKS: usize = 1000;
  let source = (0..LINKS)
    .map(|index| format!("[l{index}](https://github.com/acme/pull/{index})"))
    .collect::<Vec<_>>()
    .join(" ");
  let expected = (0..LINKS)
    .map(|index| format!("l{index}"))
    .collect::<Vec<_>>()
    .join(" ");
  let (_app, mut tree) = mount(
    MarkdownProps::new(source)
      .link_presentation(present_by_kind)
      .width(600.0),
  );
  assert!(
    has_element_with_text(&mut tree, &expected),
    "the paragraph's content is its words, without 1000 hosts and 4000 isolate marks"
  );
}

//! The blocks of the design's document: GitHub's admonitions, `<details>`
//! and `<kbd>` as the parser reads them; numbered lists, bullets and tasks,
//! the table's header and stripes, a note on the callout's look, a details
//! block that opens and closes, the footnotes at the end and the way to and
//! from them, code and keys on their boxes, and the colors of the theme's
//! roles in light and dark.

use std::sync::{
  Arc, Mutex,
  atomic::{AtomicBool, Ordering},
};

use lurq::{
  app::{App, Tree, events::MouseButton, theme::PaletteColor, window::Appearance},
  components::MarkdownProps,
  layout::quad::QuadContent,
  markdown::{MarkdownAdmonitionKind, MarkdownBlock, MarkdownInline, parse_markdown},
};

use super::links::{bounds_of, has_element_with_text, mount, pass, quads};
use crate::support::{TestSurface, pointer_click};

fn palette(app: &App, role: PaletteColor) -> lurq::node::color::Color {
  app.theme().palette().get(role)
}

/// The fills of `color` drawn, as `(x, y, width, height)`.
fn fills(tree: &Tree, color: lurq::node::color::Color) -> Vec<(f32, f32, f32, f32)> {
  quads(tree)
    .into_iter()
    .filter(|quad| matches!(&quad.content, QuadContent::Rect { color: fill, .. } if *fill == color))
    .map(|quad| (quad.x, quad.y, quad.width, quad.height))
    .collect()
}

/// The color the words `text` are drawn in, among the document's runs and what it draws beside them.
fn color_of(tree: &Tree, text: &str) -> Option<lurq::node::color::Color> {
  super::links::type_of(tree, text).map(|style| style.color)
}

fn click(app: &mut App, tree: &mut Tree, text: &str) {
  let rect = bounds_of(tree, text);
  pointer_click(
    tree,
    rect.x + rect.width / 2.0,
    rect.y + rect.height / 2.0,
    MouseButton::Left,
  );
  pass(app, tree);
  pass(app, tree);
}

#[test]
fn the_parser_reads_admonitions_details_and_keys() {
  let document = parse_markdown(
    "> [!TIP]\n> Use it.\n\n<details open>\n<summary>Platform notes</summary>\n\nTwo passes.\n\n</details>\n\nPress \
     <kbd>Ctrl</kbd>.\n",
  );
  assert!(matches!(
    &document.blocks[0],
    MarkdownBlock::Admonition { kind: MarkdownAdmonitionKind::Tip, blocks } if blocks.len() == 1
  ));
  match &document.blocks[1] {
    MarkdownBlock::Details { summary, open, blocks } => {
      assert_eq!(summary, "Platform notes");
      assert!(*open);
      assert!(matches!(&blocks[0], MarkdownBlock::Paragraph(_)));
    }
    other => panic!("a details block: {other:?}"),
  }
  match &document.blocks[2] {
    MarkdownBlock::Paragraph(inlines) => assert!(inlines.contains(&MarkdownInline::Kbd("Ctrl".to_owned()))),
    other => panic!("a paragraph: {other:?}"),
  }
  // A quote with no kind is a quote.
  assert!(matches!(
    &parse_markdown("> Just a quote.").blocks[0],
    MarkdownBlock::BlockQuote(_)
  ));
}

#[test]
fn a_list_is_numbered_at_the_end_of_its_column_or_bulleted_and_copies_its_marker() {
  let source = "1. one\n2. two\n\n- dot\n  - ring\n";
  let (_app, mut tree) = mount(MarkdownProps::new(source).selectable(true).width(400.0));
  let one = bounds_of(&mut tree, "1.");
  let words = bounds_of(&mut tree, "one");
  // The recipe's list: the item 24 in, its number ending 6 before it.
  near(words.x, 24.0, "the item 24 in");
  near(one.x + one.width, 18.0, "the number at the end of its column");
  // A bullet is a dot, and no glyph: a selection over the item copies its `-`.
  let dot = bounds_of(&mut tree, "dot");
  let ring = bounds_of(&mut tree, "ring");
  let mut page = crate::support::selection::Page::without_inks(_app, tree, 1.0);
  page.drag(
    (dot.x + 1.0, dot.y + dot.height / 2.0),
    (ring.x + ring.width - 1.0, ring.y + ring.height / 2.0),
  );
  assert_eq!(page.selected().as_deref(), Some("- dot\n- ring"));
}

#[test]
fn a_task_is_a_checkbox_read_only_unless_the_app_takes_its_change() {
  let source = "- [x] done\n- [ ] open\n";
  let (mut app, mut tree) = mount(MarkdownProps::new(source).width(400.0));
  // The checked box is on the primary fill, the other is not.
  let primary = fills(&tree, palette(&app, PaletteColor::Primary));
  assert_eq!(primary.len(), 1, "one box checked: {primary:?}");
  assert!(
    !has_element_with_text(&mut tree, "[x] done"),
    "the box stands for the marker"
  );
  // A task that is done is in the muted foreground.
  assert_eq!(
    color_of(&tree, "done"),
    Some(palette(&app, PaletteColor::MutedForeground))
  );
  // Read only: a press on the open task's box checks nothing.
  let open = bounds_of(&mut tree, "open");
  pointer_click(&mut tree, open.x - 18.0, open.y + open.height / 2.0, MouseButton::Left);
  pass(&mut app, &mut tree);
  assert_eq!(fills(&tree, palette(&app, PaletteColor::Primary)).len(), 1);

  let told = Arc::new(Mutex::new(Vec::new()));
  let heard = told.clone();
  let (mut app2, mut tree2) = mount(
    MarkdownProps::new(source)
      .width(400.0)
      .on_task_change(move |index, checked| heard.lock().unwrap().push((index, checked))),
  );
  // The box is 10 before the task's words, 14 square.
  let open = bounds_of(&mut tree2, "open");
  pointer_click(&mut tree2, open.x - 18.0, open.y + open.height / 2.0, MouseButton::Left);
  pass(&mut app2, &mut tree2);
  assert_eq!(told.lock().unwrap().as_slice(), [(1, true)]);
}

/// The squares of 14 drawn: a task's box and what is drawn in it, each with whether it is filled with `fill`.
fn task_boxes(tree: &Tree, fill: lurq::node::color::Color) -> Vec<(f32, f32, bool)> {
  quads(tree)
    .into_iter()
    .filter(|quad| quad.width == 14.0 && quad.height == 14.0)
    .map(|quad| {
      let filled = matches!(&quad.content, QuadContent::Rect { color, .. } if *color == fill);
      (quad.x, quad.y, filled)
    })
    .collect()
}

#[test]
fn a_tasks_box_is_the_recipes_whether_the_app_takes_its_change_or_not() {
  use lurq::ui::RichTextEditorPart;
  let source = "- [x] done\n- [ ] open\n";
  // The box an editor draws: 14 square, the done one on the primary fill.
  let (app, tree) = mount(MarkdownProps::new(source).width(400.0));
  let read = task_boxes(&tree, palette(&app, PaletteColor::Primary));
  assert_eq!(
    read.iter().filter(|square| square.2).count(),
    1,
    "the done box is filled: {read:?}"
  );
  // A document that takes a task's change draws the same boxes: what takes the press is over them, and draws
  // nothing.
  let (app, tree) = mount(MarkdownProps::new(source).width(400.0).on_task_change(|_, _| {}));
  assert_eq!(task_boxes(&tree, palette(&app, PaletteColor::Primary)), read);
  // A document styles the part, as an editor does.
  let marked = lurq::node::color::Color::from_hex("#123456");
  let (_app, tree) = mount(
    MarkdownProps::new(source)
      .width(400.0)
      .part_style(RichTextEditorPart::ChecklistMarkChecked, move |s| s.background(marked)),
  );
  assert_eq!(
    task_boxes(&tree, marked).iter().filter(|square| square.2).count(),
    1,
    "the done box in the part's fill"
  );
}

#[test]
fn a_theme_draws_a_tasks_box_by_the_editors_recipe() {
  use lurq::ui::{RichTextEditor, RichTextEditorPart};
  let mut app = App::new();
  app.theme().patch_recipe::<RichTextEditor>(|rules| {
    rules.base(RichTextEditorPart::ChecklistMarkChecked, |s| {
      s.background(PaletteColor::Destructive)
    })
  });
  let mut tree = Tree::new();
  tree.mount_root::<super::links::MarkdownRoot>(&mut app, MarkdownProps::new("- [x] done\n").width(400.0));
  tree.pass(&mut app, &TestSurface);
  let boxes = task_boxes(&tree, palette(&app, PaletteColor::Destructive));
  assert!(
    boxes.iter().any(|square| square.2),
    "the box is in the theme's look for it: {boxes:?}"
  );
}

#[test]
fn a_task_lists_lines_are_as_high_as_its_part_says_and_its_boxes_on_their_first() {
  use lurq::ui::RichTextEditorPart;
  let source = "- [ ] one\n- [x] two\n\nAfter.\n";
  let tops = |props: MarkdownProps| {
    let (app, mut tree) = mount(props.width(400.0));
    let one = bounds_of(&mut tree, "one");
    let two = bounds_of(&mut tree, "two");
    let size = style_of(&tree, "After.").expect("the paragraph's style").font_size;
    // The boxes, 14 square, each centered on its task's first line.
    let mut boxes: Vec<f32> = task_boxes(&tree, palette(&app, PaletteColor::Primary))
      .into_iter()
      .map(|square| square.1)
      .collect();
    boxes.dedup();
    (one, two, size, boxes)
  };

  // By default a task's line is the document's, and two tasks are the document's gap apart.
  let (one, two, size, _) = tops(MarkdownProps::new(source));
  near(one.height, 18.0, "a row of the document");
  near(two.y - one.y, 18.0 + 10.0, "the default step");

  // Items 20 high and 4 apart, in type of `size`, without a change to any other block.
  let (one, two, _, boxes) = tops(
    MarkdownProps::new(source).part_style(RichTextEditorPart::Checklist, move |s| {
      s.line_height(20.0 / size).gap(4.0)
    }),
  );
  near(one.height, 20.0, "a task's line");
  near(two.y - one.y, 24.0, "20 high and 4 apart");
  assert!(boxes.len() >= 2, "both boxes: {boxes:?}");
  near(boxes[0], one.y + 3.0, "the first box on its line");
  near(boxes[1], two.y + 3.0, "the second box on its line");
}

#[test]
fn a_tables_header_is_on_the_bars_fill_and_every_other_row_is_striped() {
  let (app, tree) = mount(
    MarkdownProps::new(
      "| a | b |
| --- | ---: |
| 1 | 2 |
| 3 | 4 |
| 5 | 6 |
",
    )
    .width(400.0),
  );
  // The header's row, on the bar's fill (the light palette's white, a line under it)...
  let header: Vec<_> = fills(&tree, palette(&app, PaletteColor::Bar))
    .into_iter()
    .filter(|fill| fill.1 == 0.0)
    .collect();
  assert_eq!(header.len(), 1, "the header's row: {header:?}");
  // ...and the second body row on the muted fill, as wide as the table.
  let striped = fills(&tree, palette(&app, PaletteColor::Muted));
  assert_eq!(striped.len(), 1, "{striped:?}");
  assert_eq!(header[0].2, striped[0].2, "a striped row as wide as the header");
  assert!(striped[0].1 > header[0].1);
}

#[test]
fn an_admonition_is_a_callout_with_its_title_in_its_tone() {
  let (app, mut tree) = mount(MarkdownProps::new("> [!WARNING]\n> Large radii cost more.\n").width(400.0));
  assert!(has_element_with_text(&mut tree, "Warning"));
  assert_eq!(color_of(&tree, "Warning"), Some(palette(&app, PaletteColor::Warning)));
  assert!(
    !fills(&tree, palette(&app, PaletteColor::WarningMuted)).is_empty(),
    "on the muted warning fill"
  );
}

#[test]
fn details_open_and_close_by_their_summary() {
  let (mut app, mut tree) = mount(
    MarkdownProps::new("<details>\n<summary>Platform notes</summary>\n\nTwo passes.\n\n</details>\n").width(400.0),
  );
  assert!(has_element_with_text(&mut tree, "Platform notes"));
  assert!(!has_element_with_text(&mut tree, "Two passes."), "closed to begin with");
  click(&mut app, &mut tree, "Platform notes");
  assert!(has_element_with_text(&mut tree, "Two passes."), "opened");
  click(&mut app, &mut tree, "Platform notes");
  assert!(!has_element_with_text(&mut tree, "Two passes."), "closed again");
}

#[test]
fn footnotes_stand_at_the_end_by_number_with_the_way_to_and_from_them() {
  let source = "First[^b] and second[^a].\n\n[^a]: The a note.\n\n[^b]: The b note.\n\nA last paragraph.\n";
  let (app, mut tree) = mount(MarkdownProps::new(source).width(400.0));
  // Numbered by the first reference: b is 1, a is 2.
  assert_eq!(color_of(&tree, "1"), Some(palette(&app, PaletteColor::Info)));
  let one = bounds_of(&mut tree, "1.");
  let two = bounds_of(&mut tree, "2.");
  let last = bounds_of(&mut tree, "A last paragraph.");
  assert!(one.y > last.y && two.y > one.y, "at the end, in their order");
  assert!(has_element_with_text(&mut tree, "The b note."));
  // A footnote's text is the document's, as an editor's is.
  assert_eq!(
    color_of(&tree, "The b note."),
    Some(palette(&app, PaletteColor::Foreground))
  );
  // A short rule over them: 120 wide, between the text and the first footnote.
  let rules: Vec<_> = quads(&tree)
    .into_iter()
    .filter(|quad| matches!(quad.content, QuadContent::Rect { .. }) && quad.width == 120.0 && quad.height == 1.0)
    .collect();
  assert_eq!(rules.len(), 1, "the rule over the footnotes");
  assert!(rules[0].y > last.y + last.height && rules[0].y < one.y);
}

#[test]
fn code_and_keys_in_a_sentence_are_on_their_boxes() {
  let (app, tree) = mount(MarkdownProps::new("Call `ctx.theme()` and press <kbd>Ctrl</kbd>.").width(500.0));
  // The code's box is `ui::InlineCode`'s and the key's `ui::Kbd`'s: both on the muted fill.
  let boxes = fills(&tree, palette(&app, PaletteColor::Muted));
  assert_eq!(boxes.len(), 2, "the code's and the key's: {boxes:?}");
  // The key's box has the key's edge.
  let edged = quads(&tree)
    .into_iter()
    .filter(|quad| {
      quad
        .border
        .and_then(|border| border.top)
        .is_some_and(|side| side.color == palette(&app, PaletteColor::Border))
    })
    .count();
  assert!(edged >= 1);
}

#[test]
fn the_document_follows_the_theme_light_and_dark() {
  let mut app = App::new();
  app.theme().set_preferred_appearance(Some(Appearance::Dark));
  let mut tree = Tree::new();
  tree
    .mount_root::<super::links::MarkdownRoot>(&mut app, MarkdownProps::new("A [link](https://lurq.dev).").width(400.0));
  tree.pass(&mut app, &TestSurface);
  // A link is in the theme's mark of a link: the primary color.
  let dark = palette(&app, PaletteColor::Primary);
  assert_eq!(color_of(&tree, "link"), Some(dark), "the dark palette's primary");
  app.theme().set_preferred_appearance(Some(Appearance::Light));
  pass(&mut app, &mut tree);
  pass(&mut app, &mut tree);
  let light = palette(&app, PaletteColor::Primary);
  assert_ne!(light, dark);
  assert_eq!(color_of(&tree, "link"), Some(light), "and the light one's");
  let _ = AtomicBool::new(false).load(Ordering::SeqCst);
}

thread_local! {
  static SCROLLED: std::cell::RefCell<Option<lurq::layout::layout_kind::ScrollState>> = const { std::cell::RefCell::new(None) };
}

/// A long document in a view 200 high, its footnotes far below its first line.
struct Scrolled;

impl lurq::app::component::Component for Scrolled {
  type Props = ();

  fn create(_: &mut lurq::app::ctx::Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut lurq::app::ctx::Ctx) -> impl Into<lurq::node::Element> {
    let state = SCROLLED.with(|slot| slot.borrow().clone().expect("installed"));
    let filler: String = (0..30).map(|line| format!("Paragraph {line}.\n\n")).collect();
    let source = format!("See the note[^n].\n\n{filler}[^n]: The note at the end.\n");
    // Narrower than the view: the way back is clear of the view's bar.
    lurq::components::ScrollVertical::new(lurq::components::Markdown::mount(
      ctx,
      MarkdownProps::new(source).width(360.0),
    ))
    .with_scroll_state(state)
    .size(400.0, 200.0)
  }
}

#[test]
fn a_reference_goes_to_its_footnote_and_the_way_back_returns() {
  let state = lurq::layout::layout_kind::ScrollState::new();
  SCROLLED.with(|slot| *slot.borrow_mut() = Some(state.clone()));
  let mut app = App::new();
  let mut tree = Tree::new();
  tree.mount_root::<Scrolled>(&mut app, ());
  tree.pass(&mut app, &TestSurface);
  assert_eq!(state.scroll_y(), 0.0);
  click(&mut app, &mut tree, "1");
  let down = state.scroll_y();
  assert!(down > 500.0, "at the footnote: {down}");
  // The way back: the arrow after the footnote's words.
  let note = bounds_of(&mut tree, "The note at the end.");
  pointer_click(
    &mut tree,
    note.x + note.width + 12.0,
    note.y + note.height / 2.0,
    MouseButton::Left,
  );
  pass(&mut app, &mut tree);
  pass(&mut app, &mut tree);
  assert!(state.scroll_y() < 50.0, "back at the reference: {}", state.scroll_y());
}

#[test]
fn tab_walks_the_stops_of_a_document_in_the_order_it_is_read() {
  // A document is one text, and what takes the focus in it are nodes of that text built a kind after another:
  // the bars of its blocks of code, the boxes of its tasks, its links. Tab goes through them as they are read.
  let source = "[first](/a)\n\n- [ ] a task\n\n```rust\nfn main() {}\n```\n\n[last](/b)\n";
  let (mut app, mut tree) = mount(MarkdownProps::new(source).on_task_change(|_, _| {}).width(400.0));
  let mut walked: Vec<String> = Vec::new();
  for _ in 0..8 {
    tree.key_down("Tab".into(), "Tab".into(), false, false, false);
    tree.key_up("Tab".into(), "Tab".into(), false, false, false);
    pass(&mut app, &mut tree);
    let Some(focused) = tree.focused_element() else {
      break;
    };
    let stop = format!("{} {}", focused.tag_name(), focused.text_content().unwrap_or_default());
    if walked.first() == Some(&stop) {
      break;
    }
    walked.push(stop);
  }
  assert!(
    walked.len() >= 4,
    "the links, the task's box and the block's bar: {walked:?}"
  );
  assert!(walked[0].ends_with(" first"), "the first link first: {walked:?}");
  assert!(
    walked[walked.len() - 1].ends_with(" last"),
    "the last link last: {walked:?}"
  );
}

/// The style the words `text` are drawn in.
fn style_of(tree: &Tree, text: &str) -> Option<lurq::layout::text_style::TextStyle> {
  super::links::type_of(tree, text)
}

#[test]
fn a_heading_of_each_level_is_its_part_of_the_recipe_and_a_part_draws_a_line_under_it() {
  use lurq::{app::theme::BorderSize, node::border::Border, ui::RichTextEditorPart};
  let source = "# One\n\n## Two\n\n### Three\n\n#### Four\n\n##### Five\n\n###### Six\n";
  let (app, tree) = mount(MarkdownProps::new(source).width(400.0));
  for (words, size) in [
    ("One", 28.0),
    ("Two", 22.0),
    ("Three", 18.0),
    ("Four", 16.0),
    ("Five", 14.0),
    ("Six", 12.0),
  ] {
    assert_eq!(size_of(&tree, words), Some(size), "{words}");
  }
  assert_eq!(color_of(&tree, "Five"), Some(palette(&app, PaletteColor::Foreground)));
  assert_eq!(
    color_of(&tree, "Six"),
    Some(palette(&app, PaletteColor::MutedForeground))
  );
  // No line under a heading unless its part has an underline.
  let lines = |tree: &Tree, app: &App| {
    fills(tree, palette(app, PaletteColor::Destructive))
      .into_iter()
      .filter(|line| line.3 == 1.0)
      .collect::<Vec<_>>()
  };
  assert!(lines(&tree, &app).is_empty());
  let (app, mut tree) = mount(
    MarkdownProps::new("## Two\n\nWords.\n")
      .width(400.0)
      .part_style(RichTextEditorPart::Heading2, |s| {
        s.underline(Border::inside(BorderSize::Sm, PaletteColor::Destructive))
      }),
  );
  let under = lines(&tree, &app);
  assert_eq!(under.len(), 1, "the line under the heading: {under:?}");
  let (two, words) = (bounds_of(&mut tree, "Two"), bounds_of(&mut tree, "Words."));
  assert_eq!(under[0].2, 400.0, "as wide as the document");
  assert!(
    under[0].1 >= two.y + two.height - 1.0 && under[0].1 < words.y,
    "under the heading, over the text: {under:?}"
  );
}

#[test]
fn a_quote_and_a_code_block_are_the_systems() {
  let (app, mut tree) = mount(MarkdownProps::new("> Said once.\n\n```rust\nfn main() {}\n```\n").width(400.0));
  // A quote is the recipe's: its words in the document's type in the muted foreground, after a bar of 3.
  let said = style_of(&tree, "Said once.").expect("the quote's words are drawn");
  assert_eq!(said.font_size, 14.0);
  assert_eq!(said.style, lurq::layout::text_style::FontStyle::Normal);
  assert_eq!(said.color, palette(&app, PaletteColor::MutedForeground));
  near(bounds_of(&mut tree, "Said once.").x, 14.0, "the words 14 in");
  // A code block is `ui::CodeBlock`: its bar on the bar's fill, named by its language, a keyword in the info color.
  assert!(has_element_with_text(&mut tree, "rust"), "the language names the block");
  let bar = fills(&tree, palette(&app, PaletteColor::Bar));
  assert!(bar.iter().any(|fill| fill.3 == 36.0), "a bar of 36: {bar:?}");
  assert_eq!(color_of(&tree, "fn"), Some(palette(&app, PaletteColor::Info)));
}

#[test]
fn a_fence_is_colored_by_its_languages_tokenizer_and_a_new_one_draws_it_again() {
  // lurq's own for SQL and YAML, and a language of the app's, which has none yet.
  let source = "```sql\nSELECT 1\n```\n\n```yaml\nname: x\n```\n\n```lang-of-the-markdown-tests\nalpha beta\n```\n";
  let (mut app, mut tree) = mount(MarkdownProps::new(source).width(400.0));
  assert_eq!(color_of(&tree, "SELECT"), Some(palette(&app, PaletteColor::Info)));
  assert_eq!(color_of(&tree, "1"), Some(palette(&app, PaletteColor::Warning)));
  assert_eq!(
    color_of(&tree, "name"),
    Some(palette(&app, PaletteColor::Info)),
    "a key"
  );
  assert_eq!(
    color_of(&tree, "alpha beta"),
    Some(palette(&app, PaletteColor::Foreground)),
    "plain"
  );
  // A tokenizer registered for it: the block, mounted and kept while its code is the same, is drawn again.
  app.register_tokenizer("lang-of-the-markdown-tests", |_: &str| {
    vec![lurq::code::CodeToken::new(0..5, lurq::code::token::STRING)]
  });
  for _ in 0..2 {
    pass(&mut app, &mut tree);
  }
  assert_eq!(color_of(&tree, "alpha"), Some(palette(&app, PaletteColor::Success)));
}

#[test]
fn a_long_fence_paints_the_lines_in_the_window() {
  let lines: Vec<String> = (0..3_000).map(|index| format!("let line_{index} = {index};")).collect();
  let source = format!("Before.\n\n```rust\n{}\n```\n\nAfter.\n", lines.join("\n"));
  let mut app = App::new();
  let mut tree = Tree::new();
  tree.resize(440, 800);
  tree.mount_root::<super::links::MarkdownRoot>(&mut app, MarkdownProps::new(source.as_str()).width(400.0));
  for _ in 0..3 {
    pass(&mut app, &mut tree);
  }
  let painted: usize = quads(&tree)
    .iter()
    .map(|quad| match &quad.content {
      QuadContent::RichText { spans, .. } => spans.iter().map(|span| span.text.matches("line_").count()).sum(),
      _ => 0,
    })
    .sum();
  assert!(painted > 0 && painted <= 3 * 64, "{painted} lines painted of 3 000");
  assert_eq!(color_of(&tree, "let"), Some(palette(&app, PaletteColor::Info)));
}

#[test]
fn a_selection_across_the_systems_parts_copies_words_and_no_glyphs() {
  let source = "First.\n\n- [x] done\n\n> [!NOTE]\n> Noted.\n\n```rust\nfn main() {}\n```\n\nLast.\n";
  let mut app = App::new();
  let mut tree = Tree::new();
  tree.resize(440, 1200);
  tree.mount_root::<super::links::MarkdownRoot>(&mut app, MarkdownProps::new(source).selectable(true).width(400.0));
  for _ in 0..3 {
    pass(&mut app, &mut tree);
  }
  let first = bounds_of(&mut tree, "First.");
  let last = bounds_of(&mut tree, "Last.");
  let mut page = crate::support::selection::Page::without_inks(app, tree, 1.0);
  page.drag(
    (first.x + 1.0, first.y + first.height / 2.0),
    (last.x + last.width - 1.0, last.y + last.height / 2.0),
  );
  let copied = page.selected().expect("a selection across the document");
  assert!(
    copied.contains("done") && copied.contains("Noted.") && copied.contains("fn main() {}"),
    "{copied:?}"
  );
  assert!(
    !copied.chars().any(|ch| ('\u{e000}'..='\u{f8ff}').contains(&ch)),
    "no glyph of a checkbox, a callout or a copy button: {copied:?}"
  );
}

/// A document that fits its content, at the start of a row: as wide as its line.
struct Hugged;

impl lurq::app::component::Component for Hugged {
  type Props = MarkdownProps;

  fn create(_ctx: &mut lurq::app::ctx::Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut lurq::app::ctx::Ctx) -> impl Into<lurq::node::Element> {
    let props = ctx.props::<Self::Props>().clone().fit_content(true);
    lurq::components::Row::new()
      .align_items(lurq::layout::Alignment::Start)
      .child(lurq::components::Markdown::mount(ctx, props))
  }
}

/// Where the paragraph of a document that fits its content is drawn: its start and its width.
fn line_of(source: &str) -> (Tree, f32, f32) {
  let mut app = App::new();
  let mut tree = Tree::new();
  tree.mount_root::<Hugged>(&mut app, MarkdownProps::new(source));
  tree.pass(&mut app, &TestSurface);
  let quad = quads(&tree)
    .into_iter()
    .find(|quad| matches!(&quad.content, QuadContent::RichText { .. } | QuadContent::Text { .. }))
    .expect("the paragraph is drawn");
  let (x, width) = (quad.x, quad.width);
  (tree, x, width)
}

/// The width of `source` as a line of the document's text.
fn width_of(source: &str) -> f32 {
  line_of(source).2
}

/// The boxes of keys and code in `tree`, from the start of the line.
fn boxes(tree: &Tree) -> Vec<(f32, f32, f32, f32)> {
  let mut boxes = fills(tree, App::new().theme().palette().get(PaletteColor::Muted));
  boxes.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)));
  boxes
}

fn near(a: f32, b: f32, what: &str) {
  assert!((a - b).abs() <= 0.75, "{what}: {a} where {b}");
}

#[test]
fn keys_stand_between_the_spaces_of_their_sentence_the_designs_gap_apart() {
  // The design's Keyboard run: Press, Ctrl, K and the rest 6 apart.
  let gap = 6.0;
  let (tree, x, width) = line_of("Press <kbd>Ctrl</kbd> <kbd>K</kbd> to search the docs.");
  let keys = boxes(&tree);
  assert_eq!(keys.len(), 2, "{keys:?}");
  let (ctrl, k) = (keys[0], keys[1]);
  near(ctrl.0, x + width_of("Press") + gap, "Ctrl 6 after Press");
  near(k.0, ctrl.0 + ctrl.2 + gap, "K 6 after Ctrl");
  near(
    x + width,
    k.0 + k.2 + gap + width_of("to search the docs."),
    "the rest 6 after K",
  );
  // The spaces are the sentence's own: it copies as written.
  assert_eq!(
    MarkdownProps::new("Press <kbd>Ctrl</kbd> <kbd>K</kbd> to search the docs.").rendered_text(),
    "Press Ctrl K to search the docs."
  );
}

#[test]
fn a_key_at_the_start_or_the_end_of_a_paragraph_is_inside_its_line() {
  let (tree, x, _) = line_of("<kbd>Esc</kbd> closes it.");
  near(
    boxes(&tree)[0].0,
    x,
    "a key that starts the line, its box at the line's start",
  );
  let (tree, x, width) = line_of("Close it with <kbd>Esc</kbd>");
  let key = boxes(&tree)[0];
  near(
    key.0 + key.2,
    x + width,
    "a key that ends the line, its box at the line's end",
  );
}

#[test]
fn two_keys_with_a_plus_between_them_or_nothing() {
  let plus = width_of("a+a") - width_of("aa");
  let (tree, ..) = line_of("<kbd>Ctrl</kbd>+<kbd>K</kbd>");
  let keys = boxes(&tree);
  near(keys[1].0 - (keys[0].0 + keys[0].2), plus, "the plus between the boxes");
  let (tree, ..) = line_of("<kbd>Ctrl</kbd><kbd>K</kbd>");
  let keys = boxes(&tree);
  near(
    keys[1].0,
    keys[0].0 + keys[0].2,
    "with nothing between them, the boxes meet and do not overlap",
  );
}

#[test]
fn code_beside_a_comma_ends_where_the_comma_starts() {
  let (tree, x, width) = line_of("Call `ctx.theme()`, then render.");
  let code = boxes(&tree)[0];
  near(
    x + width,
    code.0 + code.2 + width_of(", then render."),
    "the comma right after the box",
  );
  near(
    code.0,
    x + width_of("Call") + 6.0,
    "the design's gap before the box, where a space stands",
  );
}

#[test]
fn a_key_goes_to_the_next_line_whole_and_a_line_starts_with_no_space() {
  let (_app, tree) = mount(MarkdownProps::new("<kbd>Ctrl</kbd> <kbd>K</kbd>").width(50.0));
  let keys = boxes(&tree);
  assert_eq!(keys.len(), 2, "{keys:?}");
  assert!(keys[1].1 > keys[0].1, "K on the next line: {keys:?}");
  near(keys[1].0, keys[0].0, "at the line's start, as Ctrl is");
}

#[test]
fn what_a_key_copies_is_its_words_and_the_spaces_around_it() {
  let props = MarkdownProps::new("Press <kbd>Ctrl</kbd> <kbd>K</kbd> to search, or `/`.");
  assert_eq!(props.rendered_text(), "Press Ctrl K to search, or /.");
}

/// The size the words `text` are drawn at, among the document's runs.
fn size_of(tree: &Tree, text: &str) -> Option<f32> {
  style_of(tree, text).map(|style| style.font_size)
}

#[test]
fn keys_and_code_keep_their_size_and_the_words_after_them_theirs() {
  let (_, tree) = mount(MarkdownProps::new("<kbd>Esc</kbd> closes it, `Tab` moves on.").width(500.0));
  // A key in the type of `ui::Kbd`'s label and code in `ui::InlineCode`'s, in a document of 14.
  near(size_of(&tree, "Esc").expect("the key"), 11.0, "a key at 11");
  near(size_of(&tree, "Tab").expect("the code"), 13.0, "code at 13");
  assert_eq!(
    size_of(&tree, " closes it, "),
    Some(14.0),
    "the words at the document's 14"
  );
  // Drawn at their sizes too: the words after a key that starts the paragraph are as wide as they are alone.
  let alone = width_of("closes it");
  let (tree, x, width) = line_of("<kbd>Esc</kbd> closes it");
  let key = boxes(&tree)[0];
  near(
    x + width,
    key.0 + key.2 + 6.0 + alone,
    "the words after the key at their own size",
  );
}

#[test]
fn a_footnotes_number_is_raised_above_the_line() {
  let (_, tree) = mount(MarkdownProps::new("Frame time stayed under 7 ms[^1].\n\n[^1]: Measured.").width(500.0));
  let reference = style_of(&tree, "1").expect("the reference is drawn");
  // 11 in a document of 15: of the document's 14 here.
  near(reference.font_size, 14.0 * 11.0 / 15.0, "the number's size");
  // Its top at the line's top, as the design draws it: 0.45 of the text's 14 above the baseline.
  assert!(
    (reference.baseline_shift - 6.3).abs() < 0.01,
    "{}",
    reference.baseline_shift
  );
  assert_eq!(
    style_of(&tree, "Frame time stayed under 7 ms").map(|style| style.baseline_shift),
    Some(0.0)
  );
}

/// All the text drawn, run after run.
fn drawn(tree: &Tree) -> String {
  quads(tree)
    .into_iter()
    .map(|quad| match quad.content {
      QuadContent::Text { text, .. } => text.to_string(),
      QuadContent::RichText { spans, .. } => spans.iter().map(|span| span.text.to_string()).collect(),
      _ => String::new(),
    })
    .collect::<Vec<_>>()
    .join("\n")
}

#[test]
fn an_app_gives_a_documents_code_blocks_what_a_code_block_has() {
  let source = "Run it:\n\n```text\none\ntwo\nthree\nfour\nfive\n```\n";
  let (mut app, mut tree) = mount(
    MarkdownProps::new(source)
      .width(400.0)
      .code_blocks(|block, code| block.bar_meta(&format!("{} lines", code.lines())).fold(2)),
  );
  assert!(
    has_element_with_text(&mut tree, "5 lines"),
    "the bar says how many lines"
  );
  let shown = drawn(&tree);
  assert!(
    shown.contains("two") && !shown.contains("three"),
    "folded after two: {shown}"
  );
  let at = bounds_of(&mut tree, "Show all");
  pointer_click(
    &mut tree,
    at.x + at.width / 2.0,
    at.y + at.height / 2.0,
    MouseButton::Left,
  );
  pass(&mut app, &mut tree);
  pass(&mut app, &mut tree);
  assert!(drawn(&tree).contains("five"), "a person unfolds it");
}

#[cfg(any(feature = "devtools", feature = "mcp"))]
#[test]
fn the_copy_button_of_a_short_block_says_it_copied() {
  use lurq::app::ClipboardWriter;

  struct Clipboard;

  impl ClipboardWriter for Clipboard {
    fn write_text(&self, _: &str) -> bool {
      true
    }
  }

  let (mut app, mut tree) = mount(
    MarkdownProps::new("```rust\nlet one = 1;\n```\n")
      .code_blocks(|block, _| block.id("code"))
      .width(300.0),
  );
  tree.set_clipboard_writer(Some(std::sync::Arc::new(Clipboard)));
  let name = |tree: &mut Tree| {
    tree
      .get_element_by_id_mut("code-copy")
      .and_then(|button| button.description("a11y_name"))
  };
  let before = name(&mut tree);
  assert!(before.is_some() && before.as_deref() != Some("Copied"));
  let button = tree
    .get_element_by_id_mut("code-copy")
    .and_then(|button| button.bounds())
    .unwrap();
  let (x, y) = (button.x + button.width / 2.0, button.y + button.height / 2.0);
  tree.mouse_move(x, y);
  tree.mouse_down(x, y, MouseButton::Left);
  tree.mouse_up(x, y, MouseButton::Left);
  pass(&mut app, &mut tree);
  assert_eq!(name(&mut tree).as_deref(), Some("Copied"));
  tree.tick_timers_at(std::time::Instant::now() + 2 * lurq::ui::CODE_BLOCK_COPIED_FOR);
  pass(&mut app, &mut tree);
  assert_eq!(name(&mut tree), before, "for a while only");
}

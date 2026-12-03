//! A document reads in a `Markdown` as it does in a rich text editor. A paragraph, given the same room round its
//! code, has each of its letters on the same row in both, at every width: the two lay their text out with one
//! engine and draw it from one recipe, so no width breaks a line in one and not in the other. And an editor that
//! takes no change shows a whole document as `Markdown` draws it, quad for quad.

use lurq::{
  app::{App, theme::ThemeTextMarks},
  components::{Column, Markdown, MarkdownProps, RichText, TextHighlight},
  core::Signal,
  layout::quad::QuadContent,
  node::color::Color,
  ui::{InlineCode, InlineCodePart, RichTextEditor, RichTextEditorPart},
};

use super::stage::Stage;

const MARK: Color = Color::new(255, 0, 255, 255);
/// The widths of text a paragraph is laid out at, in both: every other pixel from 180 to 560.
fn widths() -> impl Iterator<Item = usize> {
  (180..=560).step_by(2)
}
/// The room round code in a sentence, in both.
const ROOM: f32 = 5.0;

/// An app whose code in a sentence is in a type of its own, with room round it in the design system's inline
/// code: the document and the editor are both drawn from the theme's marks and from the editor's recipe.
fn app() -> App {
  let app = App::new();
  let theme = app.theme();
  let mut marks = ThemeTextMarks::clone(&theme.text_marks());
  marks.code.font_family = Some("monospace".into());
  marks.code.font_size_scale = Some(13.0 / 15.0);
  theme.set_text_marks(marks);
  theme.patch_recipe::<InlineCode>(|recipe| recipe.base(InlineCodePart::Root, |s| s.padding_x(ROOM)));
  app
}

/// A fill behind each letter of `text`, to find the row it stands on.
fn letters(text: &str) -> Vec<TextHighlight> {
  text
    .char_indices()
    .filter(|(_, letter)| !letter.is_whitespace())
    .map(|(at, letter)| TextHighlight::new(at..at + letter.len_utf8(), MARK))
    .collect()
}

/// The fills behind the letters, in the order of the text: where each starts and its top.
fn fills(stage: &Stage, count: usize) -> Vec<(f32, f32)> {
  let fills: Vec<(f32, f32)> = stage
    .quads()
    .into_iter()
    .filter(|quad| matches!(&quad.content, QuadContent::Rect { color, .. } if *color == MARK))
    .map(|quad| (quad.x, quad.y))
    .collect();
  assert_eq!(fills.len(), count, "a fill for each letter");
  fills
}

/// The row each letter stands on, by the tops of the fills behind them, in the order of the text.
fn rows(stage: &Stage, count: usize) -> Vec<usize> {
  let tops: Vec<f32> = fills(stage, count).into_iter().map(|(_, top)| top).collect();
  let mut distinct: Vec<f32> = Vec::new();
  for top in &tops {
    if !distinct.iter().any(|known| (known - top).abs() < 0.5) {
      distinct.push(*top);
    }
  }
  distinct.sort_by(f32::total_cmp);
  tops
    .iter()
    .map(|top| distinct.iter().position(|known| (known - top).abs() < 0.5).unwrap())
    .collect()
}

/// What shows a source: a `Markdown`, an editor that takes no change, or an editor that is typed in.
#[derive(Clone, Copy, PartialEq)]
enum By {
  Document,
  Read,
  Typed,
}

/// How `source` breaks with each of the widths of text: the rows of its letters at each. The editor's box
/// is wider than its text by its padding and its edge, which the first letter's place tells.
fn breaks(source: &'static str, by: By) -> Vec<Vec<usize>> {
  let width = Signal::new(600.0_f32);
  let document = RichText::from_markdown(source);
  let text = document.text.clone();
  let count = letters(&text).len();
  let value = Signal::new(document);
  let (held, wide, marked) = (value.clone(), width.clone(), text.clone());
  let mut stage = Stage::first_frame_in(app(), 800.0, 2000.0, move |ctx| {
    let shown = if by != By::Document {
      RichTextEditor::new(held.clone())
        .read_only(by == By::Read)
        .toolbar(false)
        .footer(false)
        .full_width(true)
        .rows(1, 200)
        .style(RichTextEditorPart::InlineCode, |s| s.padding_x(ROOM))
        .highlights(letters(&marked))
        .mount(ctx)
    } else {
      Markdown::mount(
        ctx,
        MarkdownProps::new(source)
          .part_style(RichTextEditorPart::InlineCode, |s| s.padding_x(ROOM))
          .highlights(letters(&marked)),
      )
    };
    Column::new().width(wide.get()).child(shown).into()
  });
  stage.pass();
  // The text starts this far inside the box, and ends as far inside it.
  let inset = fills(&stage, count)[0].0;
  widths()
    .map(|text_width| {
      width.set(text_width as f32 + 2.0 * inset);
      stage.frame();
      rows(&stage, count)
    })
    .collect()
}

fn assert_breaks_alike(source: &'static str) {
  assert_breaks_as(source, By::Read);
}

/// `source` has each of its letters on the same row in a `Markdown` as in an editor that shows it `by`, at every
/// width.
fn assert_breaks_as(source: &'static str, by: By) {
  let (document, editor) = (breaks(source, By::Document), breaks(source, by));
  let ways = |breaks: &[Vec<usize>]| {
    let mut ways = breaks.to_vec();
    ways.dedup();
    ways.len()
  };
  assert!(ways(&document) > 8, "the paragraph breaks many ways");
  let apart: Vec<usize> = (0..document.len())
    .filter(|at| document[*at] != editor[*at])
    .map(|at| 180 + 2 * at)
    .collect();
  assert!(
    apart.is_empty(),
    "{source:?} breaks otherwise in a document than in an editor at {} of {} widths of text, the first {:?}",
    apart.len(),
    document.len(),
    &apart[..apart.len().min(12)]
  );
}

#[test]
fn a_plain_paragraph_breaks_in_a_document_as_in_an_editor() {
  assert_breaks_alike(
    "The person's installed app signs in to it, checks for updates and downloads from it, and a production team \
     server is the person's own and is linked to it, while the beta server is prepared and not deployed.",
  );
}

#[test]
fn a_paragraph_with_code_breaks_in_a_document_as_in_an_editor() {
  assert_breaks_alike(
    "It runs as the public Cloud at `https://orchester.cloud` (moved from `orchester-cloud.lurq.dev` on 2026-10-25, \
     old `docs/cloud-hosting.md:269-272`), API also on its own host `api.orchester.cloud` and its `/api/v1` (old \
     `deploy/cloud/compose.portainer.yaml:81-83`, `:93`; old `deploy/cloud/Caddyfile.web:13-15`).",
  );
}

#[test]
fn a_paragraph_with_marks_breaks_in_a_document_as_in_an_editor() {
  assert_breaks_alike(
    "A **production team server** is the person's own, and *the beta server* is prepared with `orc-beta.lurq.dev`, \
     **not deployed**, ~~nor planned~~, and `code` starts a sentence: `first` word, then the **last `code`**.",
  );
}

const LINKED: &str = "Merged the fix in [the pull request of last week](/pr/412) today, with [more words of a link \
                      that is long](/more) after it, and [one](/one) more, as [the notes of the release](/notes) say.";

#[test]
fn a_link_that_reaches_the_end_of_a_row_goes_to_the_next_whole_in_a_document_and_in_an_editor() {
  // Issue #307: a document keeps a link on one row where it fits, and so does an editor, read and typed in: the
  // text does not move as the caret comes in.
  for by in [By::Read, By::Typed] {
    assert_breaks_as(LINKED, by);
    // With code in the sentence, whose room the rows are broken with.
    assert_breaks_as(
      "Run `cargo test` and read [the notes of the last release](/notes) before [you open a request](/pr/new), \
       then `git push` and tell [the team that reviews it](/team) of what `cargo` said.",
      by,
    );
  }
}

#[test]
fn an_editor_that_is_typed_in_keeps_a_link_on_one_row_where_it_fits() {
  let text = RichText::from_markdown(LINKED).text;
  // The letters of each link, by their place among the letters of the text.
  let places = |words: &str| {
    let at = text.find(words).unwrap();
    let before = letters(&text[..at]).len();
    before..before + letters(words).len()
  };
  let links = [
    places("the pull request of last week"),
    places("more words of a link that is long"),
    places("the notes of the release"),
  ];
  let rows = breaks(LINKED, By::Typed);
  let mut split = Vec::new();
  for (at, rows) in rows.iter().enumerate() {
    // Every link is narrower than the narrowest text here but the longest, which the first widths cannot hold.
    for (link, letters) in links.iter().enumerate() {
      let on = &rows[letters.clone()];
      if on.iter().any(|row| *row != on[0]) && (link != 1 || 180 + 2 * at >= 280) {
        split.push((180 + 2 * at, link));
      }
    }
  }
  assert!(split.is_empty(), "a link is on two rows at (width, link): {split:?}");
  // And the rows do end beside the links: the text breaks many ways over the widths.
  let mut ways = rows.clone();
  ways.dedup();
  assert!(ways.len() > 8, "{} ways", ways.len());
}

#[test]
fn a_paragraph_breaks_in_a_document_as_in_an_editor_that_is_typed_in() {
  assert_breaks_as(
    "A **production team server** is the person's own, and *the beta server* is prepared with `orc-beta.lurq.dev`, \
     **not deployed**, ~~nor planned~~, and `code` starts a sentence: `first` word, then the **last `code`**.",
    By::Typed,
  );
}

/// What is drawn of a document in `stage`: the text its input lays out, and every quad on the input's box, each
/// where it stands from the start of that box.
fn drawn(stage: &Stage) -> (String, f32, Vec<String>) {
  let quads = stage.quads();
  let document = quads
    .iter()
    .find(|quad| matches!(&quad.content, QuadContent::DecoratedInput { .. }))
    .expect("the document is drawn");
  let QuadContent::DecoratedInput { layout, .. } = &document.content else {
    unreachable!()
  };
  let (left, top, right, bottom) = (
    document.x,
    document.y,
    document.x + document.width,
    document.y + document.height,
  );
  let on_it = quads
    .iter()
    .filter(|quad| {
      quad.x >= left - 0.01
        && quad.y >= top - 0.01
        && quad.x + quad.width <= right + 0.01
        && quad.y + quad.height <= bottom + 0.01
    })
    .map(|quad| {
      let what = match &quad.content {
        QuadContent::Rect { color, .. } => format!("rect {color:?}"),
        QuadContent::Text { text, style, .. } => format!("text {text:?} {} {:?}", style.font_size, style.color),
        QuadContent::DecoratedInput { layout, .. } => format!("document {:?}", layout.text()),
        _ => "other".to_owned(),
      };
      format!(
        "{:.1} {:.1} {:.1} {:.1} {what}",
        quad.x - left,
        quad.y - top,
        quad.width,
        quad.height
      )
    })
    .collect();
  (layout.text().to_owned(), document.width, on_it)
}

/// `source` as an editor that takes no change shows it, in a box 640 wide, or as `Markdown` draws it `width`
/// wide.
fn shown(source: &'static str, width: Option<f32>) -> (String, f32, Vec<String>) {
  let value = Signal::new(RichText::from_markdown(source));
  let mut stage = Stage::first_frame_in(App::new(), 800.0, 4000.0, move |ctx| match width {
    None => Column::new()
      .width(640.0)
      .child(
        RichTextEditor::new(value.clone())
          .read_only(true)
          .toolbar(false)
          .footer(false)
          .full_width(true)
          .rows(1, 400)
          .mount(ctx),
      )
      .into(),
    Some(width) => Column::new()
      .width(width)
      .child(Markdown::mount(ctx, MarkdownProps::new(source).selectable(true)))
      .into(),
  });
  stage.pass();
  drawn(&stage)
}

/// A document of every kind of block and mark the two draw.
const EVERYTHING: &str = "# Title

A paragraph with **bold**, *soft*, `code`, <kbd>Ctrl</kbd> and a [link](https://lurq.dev), long enough to go over \
                          to a second row of the box it is read in, and to a third where the box is narrow.

## Second

### Third

#### Fourth

- one
- two
  - nested

1. first
2. second

- [x] done
- [ ] open

> A quote.

```rust
fn main() {}
```

| a | b |
| --- | ---: |
| 1 | 2 |
| 3 | 4 |

> [!NOTE]
> Noted.

<details open>
<summary>More</summary>

Inside.

</details>

---

Text with a note[^1].

[^1]: The note.
";

#[test]
fn an_editor_that_takes_no_change_shows_a_document_as_markdown_draws_it() {
  let (text, width, editor) = shown(EVERYTHING, None);
  let (words, wide, document) = shown(EVERYTHING, Some(width));
  assert_eq!(text, words, "the same text is laid out");
  assert_eq!(width, wide);
  let apart: Vec<(usize, &String, &String)> = editor
    .iter()
    .zip(&document)
    .enumerate()
    .filter(|(_, (left, right))| left != right)
    .map(|(at, (left, right))| (at, left, right))
    .take(8)
    .collect();
  assert!(
    apart.is_empty() && editor.len() == document.len(),
    "{} quads in the editor and {} in the document, the first apart: {apart:#?}",
    editor.len(),
    document.len()
  );
}

//! A document as a styled input edits it: its text, the marks over it and
//! what each of its paragraphs is; read from Markdown and written as it.
use std::sync::Arc;

use super::{
  CellAlign, CodeForm, Container, InlineObject, InlineObjectKind, NoteKind, OBJECT_CHARACTER, ParagraphKind, Placed,
  SpanStyle, StyledSpan, StyledText, WikiLink, normalize, normalize_kinds, normalize_objects, paragraph_ranges,
  slice_objects, text_with_labels,
};
use crate::{
  app::component::{DevtoolsFormatter, DevtoolsInspectable},
  markdown::{
    Definition, MarkdownBlock, MarkdownCodeBlockKind, MarkdownHeadingLevel, MarkdownInline, MarkdownListItem,
    MarkdownOptions, MarkdownTableAlignment, MarkdownTableRow, Place, Ranged, hard_breaks, parse_markdown_ranged,
    parse_markdown_with,
  },
};

/// Formatted text: what a styled input with paragraphs holds in its
/// signals, as one value. Its paragraphs are the lines of `text`; `spans` are
/// the marks over it as UTF-8 byte ranges; `paragraphs` says what each line
/// is; `objects` are the pictures in it, each one character of `text`
/// ([`OBJECT_CHARACTER`]) and what stands there ([`InlineObject`]).
///
/// ```
/// use lurq::components::{ParagraphKind, RichText};
///
/// let notes = RichText::from_markdown("## Release notes\n\nBackdrop blur **follows clips**.\n\n- Faster shaping");
/// assert_eq!(notes.text, "Release notes\nBackdrop blur follows clips.\nFaster shaping");
/// assert_eq!(
///   notes.paragraphs,
///   [ParagraphKind::Heading(2), ParagraphKind::Body, ParagraphKind::bullet()]
/// );
/// assert_eq!(notes.to_markdown(), "## Release notes\n\nBackdrop blur **follows clips**.\n\n- Faster shaping");
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct RichText {
  pub text: String,
  pub spans: Vec<StyledSpan>,
  pub paragraphs: Vec<ParagraphKind>,
  /// The things in the text that are not text, in its order: see [`InlineObject`].
  pub objects: Vec<InlineObject>,
}

impl DevtoolsInspectable for RichText {
  fn inspect(&self, formatter: &mut DevtoolsFormatter<'_>) {
    formatter.value_debug(self);
  }
}

impl RichText {
  /// `text` with `spans` and the kinds of its paragraphs, put in the form an
  /// input keeps: the spans canonical (see [`StyledText::new`]), one kind for
  /// each line of the text, body where none was given. It holds no objects: [`Self::with_objects`] gives it them.
  pub fn new(text: impl Into<String>, spans: Vec<StyledSpan>, paragraphs: Vec<ParagraphKind>) -> Self {
    let text = text.into();
    let spans = normalize(&text, spans);
    let paragraphs = normalize_kinds(paragraphs, paragraph_ranges(&text).len());
    Self {
      text,
      spans,
      paragraphs,
      objects: Vec::new(),
    }
  }

  /// The document with `objects` for the [`OBJECT_CHARACTER`]s of its text, put in the form an input keeps: in
  /// the order of the text, and only those whose byte holds the character.
  ///
  /// ```
  /// use lurq::components::{InlineObject, RichText};
  ///
  /// let notes = RichText::plain("Dusk: \u{FFFC}").with_objects(vec![InlineObject::new(6, "photos/lake.jpg")]);
  /// assert_eq!(notes.to_markdown(), "Dusk: ![](photos/lake.jpg)");
  /// ```
  pub fn with_objects(mut self, objects: Vec<InlineObject>) -> Self {
    self.objects = normalize_objects(&self.text, objects);
    self
  }

  /// Body text with no marks.
  pub fn plain(text: impl Into<String>) -> Self {
    Self::new(text, Vec::new(), Vec::new())
  }

  /// Whether there is no text.
  pub fn is_empty(&self) -> bool {
    self.text.is_empty()
  }

  /// The text and its marks, without the kinds of its paragraphs.
  pub fn styled(&self) -> StyledText {
    StyledText {
      text: self.text.clone(),
      spans: self.spans.clone(),
    }
  }

  /// The text as plain text shows it: the label of each object in place of its character.
  pub fn plain_text(&self) -> String {
    text_with_labels(&self.text, &self.objects)
  }

  /// How many words the text has: its runs of what is not white space. An object is no word, and stands between
  /// two as a space does.
  pub fn word_count(&self) -> usize {
    if self.objects.is_empty() {
      return self.text.split_whitespace().count();
    }
    let mut objects = self.objects.iter().peekable();
    let (mut words, mut in_word) = (0, false);
    for (at, character) in self.text.char_indices() {
      let object = objects.next_if(|object| object.at == at).is_some();
      let part_of_word = !character.is_whitespace() && !object;
      words += usize::from(part_of_word && !in_word);
      in_word = part_of_word;
    }
    words
  }

  /// Each paragraph: its kind, and its text with its marks. An object of a paragraph is the
  /// [`OBJECT_CHARACTER`] in its text; `objects` holds what each is, in the order of the text.
  pub fn blocks(&self) -> Vec<(ParagraphKind, StyledText)> {
    let kinds = normalize_kinds(self.paragraphs.clone(), paragraph_ranges(&self.text).len());
    paragraph_ranges(&self.text)
      .into_iter()
      .zip(kinds)
      .map(|(range, kind)| {
        let text = StyledText {
          text: self.text[range.clone()].to_owned(),
          spans: super::slice(&self.spans, range),
        };
        (kind, text)
      })
      .collect()
  }

  /// The document a Markdown source says, as far as a styled input holds it:
  /// paragraphs, headings, lists and lists in their items (each item as deep
  /// as it is, [`ParagraphKind::depth`]), a numbered list from the number it
  /// starts at, checklists, quotes and code blocks, with bold, italic,
  /// strikethrough, inline code, math (`$x$`), keys (`<kbd>`), links with
  /// their titles and `<u>` underlines. A line break in a paragraph starts a
  /// line of it ([`ParagraphKind::Line`]). An image, `![label](source)` or
  /// `<img src alt width>`, is an object ([`InlineObject`]) where it stands,
  /// alone in its paragraph or among words. A tag of HTML among words, a
  /// reference to a footnote and `<br>` are code that is written back as it is
  /// ([`CodeForm::Source`]).
  ///
  /// A table, a note (`> [!WARNING]`), a `<details>` block and a footnote
  /// are read into paragraphs of their kinds ([`ParagraphKind::Cell`],
  /// [`ParagraphKind::Note`], [`ParagraphKind::Summary`],
  /// [`ParagraphKind::Footnote`]), a block of math and a block of HTML into
  /// their lines ([`ParagraphKind::Math`], [`ParagraphKind::Html`]). A block
  /// in a block is paragraphs that say the blocks they stand in
  /// ([`ParagraphKind::Within`]): a list in a quote, code in a note, what an
  /// item holds besides its first paragraph.
  ///
  /// A block that [`Self::to_markdown`] would not write back as the same
  /// block is kept as it is written, an object of its own paragraph
  /// ([`InlineObjectKind::Markdown`]) that the editor draws as a document
  /// does and does not take apart: two quotes one after the other, which
  /// would be written as one, a heading that is the first thing in an item,
  /// a `<details>` block whose tags say more than `open` or that has no
  /// summary. The definition of a link that no link uses, or that defines
  /// its label again, is kept so too, by itself, where it stands: in the
  /// quote, the item, the `<details>` block or the footnote it is written
  /// in. What the document says is read back from what it writes
  /// ([`Self::keeps`]).
  pub fn from_markdown(source: &str) -> Self {
    Self::read(source, None)
  }

  /// The document a Markdown source says, as [`Self::from_markdown`] reads it, with wiki links: `[[target]]` and
  /// `[[target|words]]` are links to `target` ([`WikiLink`]), which [`Self::to_markdown`] writes back as they were
  /// written. One with no words shows the title `title` gives its target, else the target itself.
  ///
  /// ```
  /// use lurq::components::RichText;
  ///
  /// let page = RichText::from_markdown_with_wiki_links("Read [[/onboarding]] first.", |target| {
  ///   (target == "/onboarding").then(|| "Onboarding".to_string())
  /// });
  /// assert_eq!(page.text, "Read Onboarding first.");
  /// assert_eq!(page.spans[0].style.link.as_deref(), Some("/onboarding"));
  /// assert_eq!(page.to_markdown(), "Read [[/onboarding]] first.");
  /// ```
  pub fn from_markdown_with_wiki_links(source: &str, title: impl Fn(&str) -> Option<String>) -> Self {
    Self::read(source, Some(&title))
  }

  /// Whether the document a Markdown source says is kept by [`Self::from_markdown`]: what
  /// [`Self::to_markdown`] writes of it reads as the same document. A soft break and a space, an indented block of
  /// code and a fenced one with no language, and an image's tag with its attributes in another order are the
  /// same. What an app asks before it lets a person edit a stored document, to open it read only where it is not.
  ///
  /// ```
  /// use lurq::components::RichText;
  ///
  /// assert!(RichText::keeps("- one\n  - inner\n- two\n\nSee [the plan](/plan \"Plan\")."));
  /// ```
  pub fn keeps(source: &str) -> bool {
    let options = MarkdownOptions::new();
    let written = Self::from_markdown(source).to_markdown();
    same_blocks(
      &parse_markdown_with(source, options).blocks,
      &parse_markdown_with(&written, options).blocks,
    )
  }

  fn read(source: &str, wiki_title: Option<TitleOf<'_>>) -> Self {
    let options = MarkdownOptions::new().wiki_links(wiki_title.is_some());
    let Ranged {
      document,
      ranges,
      places,
      definitions,
    } = parse_markdown_ranged(source, options);
    let blocks = &document.blocks;
    let check = Check::new(source, options, blocks, &places, &definitions);
    // A block the input holds so that it is written back as it is, is read; any other is kept as it is written,
    // and so is one whose tags say more than is read of them (a `<details>` block's).
    let mut kept: Vec<bool> = blocks
      .iter()
      .enumerate()
      .map(|(index, block)| places.get(index).is_some_and(Place::says_more) || !check.reads_back(block, wiki_title))
      .collect();
    let wanted = canonical_blocks(blocks);
    let mut read = Self::default();
    // What two blocks read alone write back may read as another document beside each other (two lists one
    // after the other are one): the first block that is not read back is kept too, until the whole is.
    for _ in 0..=blocks.len() {
      read = Self::assemble(source, blocks, &ranges, &kept, wiki_title, &check);
      let written = read.to_markdown();
      let again = parse_markdown_with(&written, options);
      let again = canonical_blocks(&again.blocks);
      let Some(at) = (0..wanted.len().max(again.len())).find(|&index| wanted.get(index) != again.get(index)) else {
        // The blocks are read back: a definition kept in one of them must stand in what is written where it
        // stood in the source, and the block of one that does not is kept whole.
        match check.block_that_loses_a_definition(&written) {
          Some(index) if kept.get(index) == Some(&false) => {
            kept[index] = true;
            continue;
          }
          _ => break,
        }
      };
      let last = blocks.len().saturating_sub(1);
      match (at.min(last)..blocks.len())
        .chain((0..blocks.len()).rev())
        .find(|&index| !kept[index])
      {
        Some(index) => kept[index] = true,
        None => break,
      }
    }
    // A table read into cells is remembered as its source wrote it: while its cells say what they said, it is
    // written back so, its bars and its spaces where they were.
    for (index, block) in blocks.iter().enumerate() {
      if let (MarkdownBlock::Table { .. }, false, Some(range)) = (block, kept[index], ranges.get(index)) {
        let mut reader = Reader {
          wiki_title,
          ..Reader::default()
        };
        reader.block(block, &[], None);
        remember_table(reader.finish().to_markdown(), source[range.clone()].trim_end());
      }
    }
    read
  }

  /// The document of `blocks`, each read as an input holds it or, where `kept` says, kept as it is written.
  fn assemble(
    source: &str,
    blocks: &[MarkdownBlock],
    ranges: &[std::ops::Range<usize>],
    kept: &[bool],
    wiki_title: Option<TitleOf<'_>>,
    check: &Check,
  ) -> Self {
    let mut reader = Reader {
      wiki_title,
      definitions: &check.kept_definitions,
      ..Reader::default()
    };
    // The definitions of links that are not inlined and stand in no block, before the block `index` of the
    // document: kept as they are written.
    let outside = |index: usize| {
      check
        .kept_definitions
        .iter()
        .filter(move |definition| definition.path.is_empty() && definition.before == index)
    };
    for (index, block) in blocks.iter().enumerate() {
      let range = ranges.get(index);
      for definition in outside(index) {
        reader.kept(&definition.text);
        reader.open = false;
      }
      match range {
        Some(range) if kept[index] => {
          reader.kept(&check.as_written(&source[range.clone()], block));
          reader.open = false;
        }
        _ => {
          reader.spaced_breaks = check
            .hard_breaks
            .iter()
            .filter(|(at, _)| range.is_none_or(|range| range.contains(at)))
            .map(|(_, spaces)| *spaces)
            .collect();
          // Those that stand in the block are kept in it, where they stand.
          reader.at = vec![index];
          reader.block(block, &[], None);
          reader.at.clear();
        }
      }
    }
    for definition in outside(blocks.len()) {
      reader.kept(&definition.text);
      reader.open = false;
    }
    reader.finish()
  }

  /// The document parsed Markdown says, read to be shown and never written back: what
  /// [`Markdown`](crate::components::Markdown) draws. Nothing is kept as it is written. A block of HTML is the
  /// text it says. `numbers` are the numbers of the footnotes the text refers to, by their labels: each
  /// reference is its number, a link to [`FOOTNOTE_LINK`](super::FOOTNOTE_LINK) and the label, and the
  /// footnotes stand at the end, in the order of their numbers, each after its number. A footnote nothing refers
  /// to stays where it is written, after its label.
  ///
  /// With it, the links of the document in the order of the text ([`ReadLink`]), those with no words too. A
  /// sentence with a link has no directional control or mark of its own (U+202A to U+202E, U+2066 to U+2069,
  /// U+200E, U+200F, U+061C): what shows the document puts its own round each link, and one of the text's would
  /// set which way they run. Its line and paragraph separators are line breaks, and those in a link's words are
  /// spaces, as a link's words are one line of text.
  ///
  /// `with` says the rest: the `<details>` blocks a person turned, how many links, tasks, `<details>` blocks and
  /// blocks of code were read of the document before these blocks, and what may draw a list in the document's
  /// place ([`ShownWith`]).
  pub(crate) fn shown(blocks: &[MarkdownBlock], with: ShownWith<'_>) -> Shown {
    let numbers = with.numbers;
    let mut reader = Reader {
      shown: true,
      numbers: Some(numbers),
      turned: with.turned,
      counts: with.counts,
      on_list: with.on_list,
      ..Reader::default()
    };
    let mut footnotes = Vec::new();
    for block in blocks {
      if let MarkdownBlock::FootnoteDefinition { label, .. } = block
        && let Some(number) = numbers.get(label)
      {
        footnotes.push((*number, block));
        continue;
      }
      reader.block(block, &[], None);
    }
    footnotes.sort_by_key(|(number, _)| *number);
    for (_, block) in footnotes {
      reader.block(block, &[], None);
    }
    Shown {
      links: std::mem::take(&mut reader.links),
      tasks: std::mem::take(&mut reader.tasks),
      codes: std::mem::take(&mut reader.codes),
      counts: reader.counts,
      rich: reader.finish(),
    }
  }

  /// Whether a wiki link ([`WikiLink`]) is anywhere in the text.
  pub fn has_wiki_links(&self) -> bool {
    self.spans.iter().any(|span| span.style.wiki.is_some())
  }

  /// Whether a text reads as Markdown: one of its lines starts a heading (`# ` to `###### `), an item of a list
  /// (`- `, `* `, `+ `, `1. `, `1) `), a quote (`>`) or a fence of code (three backticks or tildes), after at most
  /// three spaces; or Markdown reads a mark in it (`**bold**`, `_italic_`, `` `code` ``, `~~struck~~`,
  /// `[a link](target)`, `<u>under</u>`) or an image (`![label](source)`, `<img src="source">`). What
  /// [`Self::to_markdown`] writes of formatted text reads as Markdown;
  /// a text with neither is plain, whatever asterisks it has (`2 * 3`). What an input that keeps its formatting
  /// through the clipboard asks of a pasted text.
  ///
  /// ```
  /// use lurq::components::RichText;
  ///
  /// assert!(RichText::reads_as_markdown("## Notes\n\n- one\n- two"));
  /// assert!(RichText::reads_as_markdown("and **that** is all"));
  /// assert!(!RichText::reads_as_markdown("2 * 3 = 6, and that is all"));
  /// ```
  pub fn reads_as_markdown(text: &str) -> bool {
    text.lines().any(|line| {
      let indent = line.len() - line.trim_start_matches(' ').len();
      if indent > 3 {
        return false;
      }
      let line = &line[indent..];
      let hashes = line.len() - line.trim_start_matches('#').len();
      if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
        return true;
      }
      if line.starts_with("```") || line.starts_with("~~~") || line.starts_with('>') {
        return true;
      }
      let item = |rest: &str| rest.starts_with(' ') && !rest.trim().is_empty();
      if line.starts_with(['-', '*', '+']) && item(&line[1..]) {
        return true;
      }
      let digits = line.len() - line.trim_start_matches(|ch: char| ch.is_ascii_digit()).len();
      (1..=9).contains(&digits) && line[digits..].starts_with(['.', ')']) && item(&line[digits + 1..])
    }) || Self::has_inline_marks(text)
  }

  /// Whether Markdown reads a mark or an image in `text`: only a text with one of the characters that open one
  /// is read.
  fn has_inline_marks(text: &str) -> bool {
    if !text.contains(['*', '_', '`', '~', '[', '<']) {
      return false;
    }
    let read = Self::from_markdown(text);
    !read.spans.is_empty() || !read.objects.is_empty()
  }

  /// The document as Markdown, which [`Self::from_markdown`] reads back as
  /// the same document. An underline is written `<u>…</u>`, an object as an
  /// image: `![label](source)`, or `<img src="source" alt="label" width="320">`
  /// where it has a width, which Markdown has no other way to say. In code, a
  /// line of a block or a run of inline code, where Markdown reads no image,
  /// an object is written as its label.
  pub fn to_markdown(&self) -> String {
    let blocks = self.blocks();
    let objects: Vec<Vec<InlineObject>> = paragraph_ranges(&self.text)
      .into_iter()
      .map(|range| slice_objects(&self.objects, range))
      .collect();
    // Each paragraph as the blocks round it see it: a line stands where the paragraph it goes on does.
    let mut placed: Vec<Placed> = Vec::with_capacity(blocks.len());
    for (kind, _) in &blocks {
      let at = match (kind.is_line(), placed.last()) {
        (true, Some(owner)) => Placed {
          path: owner.path.clone(),
          leaf: *kind,
        },
        (true, None) => ParagraphKind::Body.placed(),
        (false, _) => kind.placed(),
      };
      placed.push(at);
    }
    Written {
      blocks: &blocks,
      objects: &objects,
      placed: &placed,
    }
    .write(0..blocks.len(), 0)
  }
}

/// What stands before a paragraph among those written at one depth of blocks.
#[derive(Clone, Copy, PartialEq)]
enum Before {
  /// A paragraph that is no block: what it is.
  Leaf(ParagraphKind),
  /// A block: a quote, a note, a `<details>` block, a footnote, a table.
  Block,
  /// What an item of a list holds besides its first paragraph.
  Held,
}

/// The paragraphs of a document being written as Markdown.
struct Written<'a> {
  blocks: &'a [(ParagraphKind, StyledText)],
  objects: &'a [Vec<InlineObject>],
  placed: &'a [Placed],
}

impl Written<'_> {
  /// Where the block ends that the paragraph `first` stands in at `level` of its path, before `limit`.
  fn block_end(&self, first: usize, limit: usize, level: usize) -> usize {
    (first + 1..limit)
      .find(|&next| !self.placed[next].goes_on(Some(&self.placed[next - 1]), level))
      .unwrap_or(limit)
  }

  /// Where the run of paragraphs like the paragraph `first` ends, which are no blocks at `level`: the lines of
  /// one block of code, the cells of one table.
  fn run_end(&self, first: usize, limit: usize, level: usize, same: impl Fn(ParagraphKind) -> bool) -> usize {
    (first + 1..limit)
      .find(|&next| self.placed[next].path.len() != level || !same(self.placed[next].leaf))
      .unwrap_or(limit)
  }

  /// Writes the paragraphs `range`, which stand in the same blocks down to `level`: each that stands in a block
  /// more is written with its block, whole, and the lines of what the block holds after what the block starts
  /// its lines with.
  fn write(&self, range: std::ops::Range<usize>, level: usize) -> String {
    let mut out = String::new();
    // The paragraph the paragraphs so far go on (a line after a line break goes on it), and what a line of it
    // starts with after a break: the room of its item. None where a line cannot go on it.
    let mut owner: Option<String> = None;
    // Of the lists the items so far stand in, from the outermost.
    let mut lists: Vec<ListLevel> = Vec::new();
    let mut before: Option<Before> = None;
    // Whether the paragraph before is an item with no text: what it holds starts on the line of its marker.
    let mut bare_item = false;
    let mut index = range.start;
    while index < range.end {
      let at = &self.placed[index];
      let (kind, text) = (at.leaf, &self.blocks[index].1);
      let bare = std::mem::take(&mut bare_item);
      // A block the paragraph stands in here is written whole.
      if let Some(block) = at.path.get(level).copied() {
        let end = self.block_end(index, range.end, level);
        owner = None;
        if let Container::Item { depth } = block {
          // What an item holds stands where the item's text starts, a line apart from it; what an item with no
          // text holds starts on the line of its marker (`- # Title`), where Markdown reads it as the item's.
          let depth = usize::from(depth).min(lists.len().saturating_sub(1));
          let room = lists.get(depth).map_or(0, |list| list.content);
          lists.truncate(depth + 1);
          if before.is_some() && !bare {
            out.push_str("\n\n");
          }
          indent_lines(&mut out, &self.write(index..end, level + 1), room, !bare);
          before = Some(Before::Held);
          index = end;
          continue;
        }
        if before.is_some() {
          out.push_str("\n\n");
        }
        lists.clear();
        match block {
          Container::Quote => quote_lines(&mut out, &self.write(index..end, level + 1)),
          // A note is a quote under the line that says its sort.
          Container::Note(sort) => {
            out.push_str("> [!");
            out.push_str(sort.word());
            out.push_str("]\n");
            quote_lines(&mut out, &self.write(index..end, level + 1));
          }
          // A summary is plain text in its tags, and opens its block; what the block holds is under it.
          Container::Details => {
            let summary = (at.path.len() == level + 1)
              .then_some(kind)
              .and_then(|kind| match kind {
                ParagraphKind::Summary { open } => Some(open),
                _ => None,
              });
            out.push_str(if summary == Some(true) {
              "<details open>\n<summary>"
            } else {
              "<details>\n<summary>"
            });
            let held = match summary {
              Some(_) => {
                out.push_str(&escape_summary(&text_with_labels(&text.text, &self.objects[index])));
                index + 1
              }
              None => index,
            };
            out.push_str("</summary>");
            let inner = self.write(held..end, level + 1);
            if held < end {
              out.push_str("\n\n");
              out.push_str(&inner);
            }
            out.push_str("\n\n</details>");
          }
          Container::Footnote(label) => {
            out.push_str("[^");
            out.push_str(label);
            out.push_str("]: ");
            indent_lines(&mut out, &self.write(index..end, level + 1), 4, false);
          }
          Container::Item { .. } => {}
        }
        before = Some(Before::Block);
        index = end;
        continue;
      }
      // A line after a line break goes on its paragraph; one that has none to go on is a paragraph of body text.
      if let ParagraphKind::Line { spaces } = kind
        && let Some(lead) = &owner
      {
        // In the spelling it was read with.
        out.push_str(if spaces { "  \n" } else { "\\\n" });
        out.push_str(lead);
        write_inline(&mut out, text, &self.objects[index], true);
        index += 1;
        continue;
      }
      // A footnote's first paragraph is body text in its footnote.
      let kind = match kind {
        ParagraphKind::Line { .. } | ParagraphKind::Footnote { .. } | ParagraphKind::Summary { .. } => {
          ParagraphKind::Body
        }
        kind => kind,
      };
      // A table is written whole at its first cell.
      if kind.is_cell() {
        if before.is_some() {
          out.push_str("\n\n");
        }
        let end = (index + 1..range.end)
          .find(|&next| {
            let cell = &self.placed[next];
            cell.path.len() != level || !cell.leaf.is_cell() || cell.leaf.starts_table()
          })
          .unwrap_or(range.end);
        let mut table = String::new();
        write_table(&mut table, &self.blocks[index..end], &self.objects[index..end]);
        // A table that says what a source said is written as that source wrote it.
        out.push_str(&table_as_written(&table).unwrap_or(table));
        before = Some(Before::Block);
        lists.clear();
        owner = None;
        index = end;
        continue;
      }
      // Lines Markdown reads no mark in are written whole, as one block: of code in its fence, of math between
      // its `$$`, of HTML as they are.
      if kind.is_verbatim() {
        if before.is_some() {
          out.push_str("\n\n");
        }
        let end = self.run_end(index, range.end, level, |next| next == kind);
        let (opens, closes) = match kind {
          ParagraphKind::Code { language } => (format!("```{}\n", language.unwrap_or_default()), "\n```"),
          ParagraphKind::Math => ("$$\n".to_owned(), "\n$$"),
          _ => (String::new(), ""),
        };
        out.push_str(&opens);
        for line in index..end {
          if line > index {
            out.push('\n');
          }
          out.push_str(&text_with_labels(&self.blocks[line].1.text, &self.objects[line]));
        }
        out.push_str(closes);
        before = Some(Before::Leaf(kind));
        lists.clear();
        owner = None;
        index = end;
        continue;
      }
      // An item goes on the list before it: one list deeper at most than the item before it.
      let in_list = !lists.is_empty();
      let item = kind.is_item().then(|| {
        let depth = usize::from(kind.depth());
        if in_list { depth.min(lists.len()) } else { 0 }
      });
      let goes_on_list = match item {
        Some(0) => in_list && lists.first().is_some_and(|outer| outer.dashed == dashed(kind)),
        Some(_) => true,
        None => false,
      };
      if let Some(before) = before {
        // An item after what the item before it holds is a line apart from it.
        out.push_str(if goes_on_list && before != Before::Held {
          "\n"
        } else {
          "\n\n"
        });
      }
      before = Some(Before::Leaf(kind));
      if !goes_on_list {
        lists.clear();
      }
      owner = None;
      index += 1;
      let (text, objects) = (&self.blocks[index - 1].1, &self.objects[index - 1]);
      // A block kept as it was written, alone in its paragraph, is written as it was.
      if let [kept] = objects.as_slice()
        && kept.kind == InlineObjectKind::Markdown
        && text.text == OBJECT_CHARACTER.to_string()
      {
        out.push_str(&kept.source);
        continue;
      }
      match kind {
        ParagraphKind::Heading(level) => {
          out.extend(std::iter::repeat_n('#', usize::from(level.clamp(1, 6))));
          out.push(' ');
        }
        // A divider holds no text.
        ParagraphKind::Divider => {
          out.push_str("---");
          continue;
        }
        kind if kind.is_item() => {
          let depth = item.unwrap_or(0);
          let room = depth.checked_sub(1).map_or(0, |parent| lists[parent].content);
          let number = match kind {
            ParagraphKind::Ordered { start, .. } => Some(
              lists
                .get(depth)
                .and_then(|level| level.number)
                .map_or(start, |last| last.saturating_add(1)),
            ),
            _ => None,
          };
          let marker = match (kind, number) {
            (_, Some(number)) => format!("{number}. "),
            (ParagraphKind::Checklist { checked: true, .. }, _) => "- [x] ".to_owned(),
            (ParagraphKind::Checklist { .. }, _) => "- [ ] ".to_owned(),
            _ => "- ".to_owned(),
          };
          // What is in an item starts where its text does: after a checklist's `- `, its box is in its text.
          let content = room + if number.is_some() { marker.len() } else { 2 };
          lists.truncate(depth);
          lists.push(ListLevel {
            content,
            number,
            dashed: dashed(kind),
          });
          out.extend(std::iter::repeat_n(' ', room));
          out.push_str(&marker);
          owner = Some(" ".repeat(content));
        }
        _ => owner = Some(String::new()),
      }
      let at = out.len();
      write_inline(&mut out, text, objects, kind == ParagraphKind::Body);
      bare_item = kind.is_item() && !matches!(kind, ParagraphKind::Checklist { .. }) && out.len() == at;
      // A block kept as written at an edge of body text is a block of its own already: what stands between
      // paragraphs parts it from the one before and the one after, and no empty paragraph is written there.
      if kind == ParagraphKind::Body {
        if out[at..].ends_with("\n\n") {
          out.truncate(out.len() - 2);
        }
        if out[at..].starts_with("\n\n") {
          out.replace_range(at..at + 2, "");
        }
      }
    }
    out
  }
}

/// Writes `inner` as the lines of a quote: `> ` before each, and `>` for an empty one. A quote that holds
/// nothing is `> `.
fn quote_lines(out: &mut String, inner: &str) {
  if inner.is_empty() {
    out.push_str("> ");
    return;
  }
  for (index, line) in inner.split('\n').enumerate() {
    if index > 0 {
      out.push('\n');
    }
    out.push_str(if line.is_empty() { ">" } else { "> " });
    out.push_str(line);
  }
}

/// Writes `inner` with `room` spaces before each of its lines that holds something: all of them where `first`,
/// else all but the first, which goes on what is written already.
fn indent_lines(out: &mut String, inner: &str, room: usize, first: bool) {
  for (index, line) in inner.split('\n').enumerate() {
    if index > 0 {
      out.push('\n');
    }
    if !line.is_empty() && (first || index > 0) {
      out.extend(std::iter::repeat_n(' ', room));
    }
    out.push_str(line);
  }
}

/// A summary as HTML holds it: the characters that would open a tag or an entity written as entities.
fn escape_summary(summary: &str) -> String {
  summary.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Writes a table: the cells of its head in a line, the line that says each column's alignment, and a line for
/// each of its rows, as many cells as the head has (a row an edit left short is filled with empty cells). A bar
/// in a cell is written `\|`, which is a bar of the cell to Markdown and not the end of it.
fn write_table(out: &mut String, cells: &[(ParagraphKind, StyledText)], objects: &[Vec<InlineObject>]) {
  let columns = cells
    .iter()
    .take_while(|(kind, _)| matches!(kind.leaf(), ParagraphKind::Cell { header: true, .. }))
    .count()
    .max(1);
  let mut written = 0;
  let cell = |out: &mut String, index: Option<usize>| {
    out.push_str("| ");
    if let Some(index) = index {
      let mut text = String::new();
      write_inline(&mut text, &cells[index].1, &objects[index], false);
      out.push_str(&text.replace('|', "\\|"));
    }
    out.push(' ');
  };
  while written < cells.len() {
    if written > 0 {
      out.push('\n');
    }
    for column in 0..columns {
      cell(out, (written + column < cells.len()).then_some(written + column));
    }
    out.push('|');
    // Under the head, how each column is aligned.
    if written == 0 {
      out.push('\n');
      for (kind, _) in &cells[..columns.min(cells.len())] {
        out.push_str(match kind.leaf() {
          ParagraphKind::Cell {
            align: CellAlign::Left, ..
          } => "| :-- ",
          ParagraphKind::Cell {
            align: CellAlign::Center,
            ..
          } => "| :-: ",
          ParagraphKind::Cell {
            align: CellAlign::Right,
            ..
          } => "| --: ",
          _ => "| --- ",
        });
      }
      out.push('|');
    }
    written += columns;
  }
}

/// The tables read from sources, each by what the input writes of its cells: how its source wrote it. Kept for
/// the app's life, the newest few hundred: a document saved with a table no one changed has the table as it was.
static TABLES: std::sync::LazyLock<std::sync::Mutex<std::collections::HashMap<String, Arc<str>>>> =
  std::sync::LazyLock::new(std::sync::Mutex::default);

/// How many tables are remembered as they were written.
const REMEMBERED_TABLES: usize = 512;

fn remember_table(canonical: String, written: &str) {
  // A table already written as the input writes it needs no memory.
  if canonical == written {
    return;
  }
  let mut tables = TABLES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
  if tables.len() >= REMEMBERED_TABLES && !tables.contains_key(&canonical) {
    tables.clear();
  }
  tables.insert(canonical, Arc::from(written));
}

/// How a source wrote the table the input writes as `canonical`, where one was read that says the same.
fn table_as_written(canonical: &str) -> Option<String> {
  let tables = TABLES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
  tables.get(canonical).map(|written| written.to_string())
}

/// A list an item stands in, as Markdown writes it: where the text of its items starts, the number of its last
/// item where it is a numbered list, and whether its items are written with a hyphen.
struct ListLevel {
  content: usize,
  number: Option<u32>,
  dashed: bool,
}

/// Whether an item is written with a hyphen: a bullet's and a checklist's, which are items of one list.
fn dashed(kind: ParagraphKind) -> bool {
  !matches!(kind, ParagraphKind::Ordered { .. })
}

/// What gives the title of a wiki link's target, where wiki links are read.
type TitleOf<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Builds a document from the blocks of a parsed Markdown source.
#[derive(Default)]
struct Reader<'a> {
  /// The title of a wiki link's target, where wiki links are read.
  wiki_title: Option<TitleOf<'a>>,
  text: String,
  spans: Vec<StyledSpan>,
  kinds: Vec<ParagraphKind>,
  objects: Vec<InlineObject>,
  /// Whether a paragraph is open: what is read next goes on in it.
  open: bool,
  /// Whether each line break of the block being read is written as spaces, in its order.
  spaced_breaks: std::collections::VecDeque<bool>,
  /// Whether the document is read to be shown and never written back: a block of HTML is then the text it says,
  /// as a document draws it, and not its source.
  shown: bool,
  /// The number of each footnote the text refers to, by its label, where the document is read to be shown: a
  /// reference is its number, and a footnote stands after its number.
  numbers: Option<&'a std::collections::HashMap<String, usize>>,
  /// The links of a document read to be shown, in the order of the text.
  links: Vec<ReadLink>,
  /// The words of a link of such a document are being read: a break in them is a space.
  in_link: bool,
  /// The sentence being read of such a document has a link: its directional controls are dropped.
  strips: bool,
  /// The `<details>` blocks of such a document that a person turned, by their place among its blocks.
  turned: &'a [usize],
  /// How many links, tasks, `<details>` blocks and blocks of code of such a document were read.
  counts: Counts,
  /// The tasks of such a document: the paragraph of each, and its place among the document's tasks.
  tasks: Vec<(usize, usize)>,
  /// The place of each block of code of such a document among the document's, in the order of the text.
  codes: Vec<usize>,
  /// How much longer the text such a document shows is than what was read: the code of its blocks of code and
  /// the text of what is drawn in place of its lists stand in it where one character does here.
  extra: usize,
  /// What may draw a list of such a document in the document's place.
  on_list: Option<ListHook<'a>>,
  /// The definitions of links kept as they are written, where the document is read to be written back.
  definitions: &'a [KeptDefinition],
  /// Where the block being read stands, where definitions are kept: its place among the document's blocks, and
  /// under it the place of each block it stands in among those of the block that holds it.
  at: Vec<usize>,
}

/// How many links, tasks, `<details>` blocks and blocks of code of a document were read: what gives the next of
/// each its place among the document's, across the parts it is read in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Counts {
  pub(crate) links: usize,
  pub(crate) tasks: usize,
  pub(crate) details: usize,
  pub(crate) codes: usize,
}

/// A list of a document that is read to be shown, as what may draw it in the document's place is asked.
pub(crate) struct ListRead<'a> {
  pub(crate) ordered: bool,
  pub(crate) start: Option<u64>,
  pub(crate) items: &'a [MarkdownListItem],
  /// How long the text the document shows is before the list.
  pub(crate) said: usize,
}

/// What may draw a list of a document in the document's place: given the list and how many links, tasks,
/// `<details>` blocks and blocks of code were read before it, which it counts on by what it draws, it says the
/// text of what it drew, or nothing where the document draws the list.
pub(crate) type ListHook<'a> = &'a mut dyn FnMut(&ListRead<'_>, &mut Counts) -> Option<String>;

/// What a document is read to be shown with ([`RichText::shown`]).
pub(crate) struct ShownWith<'a> {
  /// The number of each footnote the text refers to, by its label.
  pub(crate) numbers: &'a std::collections::HashMap<String, usize>,
  /// The `<details>` blocks a person turned from how the source says they are, by their place among the
  /// document's: each is read open where the source says closed, and closed where it says open.
  pub(crate) turned: &'a [usize],
  /// What was read of the document before these blocks.
  pub(crate) counts: Counts,
  pub(crate) on_list: Option<ListHook<'a>>,
}

/// A document read to be shown.
pub(crate) struct Shown {
  pub(crate) rich: RichText,
  /// Its links, in the order of the text.
  pub(crate) links: Vec<ReadLink>,
  /// Its tasks: the paragraph of each, and its place among the document's tasks.
  pub(crate) tasks: Vec<(usize, usize)>,
  /// The place of each of its blocks of code among the document's, in the order of the text.
  pub(crate) codes: Vec<usize>,
  /// What was read of the document with these blocks.
  pub(crate) counts: Counts,
}

/// A link of a document read to be shown ([`RichText::shown`]): its place among the document's links, the bytes
/// of its words in the text, which are none where it has no words, and where it leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReadLink {
  pub(crate) index: usize,
  pub(crate) words: std::ops::Range<usize>,
  pub(crate) destination: Arc<str>,
  pub(crate) title: Arc<str>,
}

/// Whether a link is among `inlines`, at any depth.
fn has_link(inlines: &[MarkdownInline]) -> bool {
  inlines.iter().any(|inline| match inline {
    MarkdownInline::Link { .. } | MarkdownInline::WikiLink { .. } => true,
    MarkdownInline::Emphasis(children) | MarkdownInline::Strong(children) | MarkdownInline::Strikethrough(children) => {
      has_link(children)
    }
    _ => false,
  })
}

impl Reader<'_> {
  /// Starts a paragraph of `kind`.
  fn start(&mut self, kind: ParagraphKind) {
    if !self.kinds.is_empty() {
      self.text.push('\n');
    }
    self.kinds.push(kind);
    self.open = true;
  }

  fn push(&mut self, text: &str, style: &SpanStyle) {
    // A sentence with a link has no directional control of its own, and its separators are line breaks: spaces
    // in the words of a link.
    let stripped;
    let text = if self.strips {
      let plain = crate::markdown::strip_bidi_controls(text);
      stripped = if self.in_link {
        crate::markdown::paragraph_breaks_as_spaces(&plain).into_owned()
      } else {
        crate::markdown::paragraph_breaks_as_line_feeds(&plain).into_owned()
      };
      stripped.as_str()
    } else {
      text
    };
    // A line break inside what the source holds as one text starts a paragraph of the kind it is in, and in a
    // document that is shown a line of the paragraph it is in.
    for (index, line) in text.split('\n').enumerate() {
      if index > 0 && self.shown && self.open {
        self.start(ParagraphKind::Line { spaces: false });
      } else if index > 0 || !self.open {
        self.start(self.kinds.last().copied().unwrap_or_default());
      }
      let line = line.trim_end_matches('\r');
      let start = self.text.len();
      self.text.push_str(line);
      if !style.is_plain() && !line.is_empty() {
        self.spans.push(StyledSpan::new(start..self.text.len(), style.clone()));
      }
    }
  }

  /// Puts an image where the text has come to, as an object: in the paragraph that is open, or in one of its own.
  fn object(&mut self, image: Image, style: &SpanStyle) {
    if !self.open {
      self.start(self.kinds.last().copied().unwrap_or_default());
    }
    let at = self.text.len();
    self.text.push(OBJECT_CHARACTER);
    if !style.is_plain() {
      self.spans.push(StyledSpan::new(at..self.text.len(), style.clone()));
    }
    self.objects.push(InlineObject {
      kind: InlineObjectKind::Picture,
      at,
      source: image.source.into(),
      label: image.label.into(),
      width: image.width,
      title: image.title.map(Into::into),
    });
  }

  /// Reads a block that stands in the blocks `inside`, outermost first. `first` is what a paragraph is here in
  /// place of body text: the item it is the first paragraph of, a footnote's first paragraph.
  fn block(&mut self, block: &MarkdownBlock, inside: &[Container], first: Option<ParagraphKind>) {
    let here = |kind: ParagraphKind| ParagraphKind::within(inside, kind);
    let held = |block: Container| [inside, &[block]].concat();
    match block {
      MarkdownBlock::Paragraph(children) => {
        self.start(here(first.unwrap_or_default()));
        self.sentence(children);
      }
      MarkdownBlock::Heading { level, children } => {
        let level = match level {
          MarkdownHeadingLevel::H1 => 1,
          MarkdownHeadingLevel::H2 => 2,
          MarkdownHeadingLevel::H3 => 3,
          MarkdownHeadingLevel::H4 => 4,
          MarkdownHeadingLevel::H5 => 5,
          MarkdownHeadingLevel::H6 => 6,
        };
        self.start(here(ParagraphKind::Heading(level)));
        self.sentence(children);
      }
      // A quote is what it holds, in it: one that holds nothing is one empty paragraph of it.
      MarkdownBlock::BlockQuote(blocks) => {
        let inner = held(Container::Quote);
        let before = self.kinds.len();
        self.held(blocks, &inner);
        if blocks.is_empty() && self.kinds.len() == before {
          self.start(ParagraphKind::within(&inner, ParagraphKind::Body));
        }
      }
      // A note is what it holds, in a note of its sort.
      MarkdownBlock::Admonition { kind: sort, blocks } => {
        use crate::markdown::MarkdownAdmonitionKind as Sort;
        let inner = held(Container::Note(match sort {
          Sort::Note => NoteKind::Note,
          Sort::Tip => NoteKind::Tip,
          Sort::Important => NoteKind::Important,
          Sort::Warning => NoteKind::Warning,
          Sort::Caution => NoteKind::Caution,
        }));
        let before = self.kinds.len();
        self.held(blocks, &inner);
        if blocks.is_empty() && self.kinds.len() == before {
          self.start(ParagraphKind::within(&inner, ParagraphKind::Body));
        }
      }
      // A `<details>` block is its summary and, under it, what it holds.
      MarkdownBlock::Details { summary, open, blocks } => {
        // A block a person turned is read as it was turned.
        let open = *open != (self.shown && self.turned.contains(&self.counts.details));
        self.start(here(ParagraphKind::Summary { open }));
        let summary = summary.replace(['\n', '\r'], " ");
        if self.shown {
          // Shown, the summary is what turns its block: a link of the document's own, by the block's place.
          let state = if open { "open" } else { "closed" };
          let target = format!("{}{}:{state}", super::DETAILS_LINK, self.counts.details);
          self.counts.details += 1;
          self.push(&summary, &SpanStyle::default().link(target.as_str()));
        } else {
          self.text.push_str(&summary);
        }
        self.open = false;
        let inner = held(Container::Details);
        self.held(blocks, &inner);
      }
      MarkdownBlock::List { ordered, start, items } => self.list(*ordered, *start, items, inside, 0),
      MarkdownBlock::CodeBlock { text, kind: code } => {
        // The fence's language is the lines', for the block's header, and what the fence says for the fence it is
        // written with.
        let (language, info) = match code {
          crate::markdown::MarkdownCodeBlockKind::Fenced { language, info } => (language.as_deref(), info.as_deref()),
          crate::markdown::MarkdownCodeBlockKind::Indented => (None, None),
        };
        // Shown, a block of code is one thing in a paragraph of its own, which a `CodeBlock` draws.
        if self.shown {
          self.code_object(here(ParagraphKind::Body), text, language.unwrap_or_default());
          self.open = false;
          return;
        }
        let said = match (language, info) {
          (Some(language), Some(info)) => Some(format!("{language} {info}")),
          (language, _) => language.map(str::to_owned),
        };
        for line in text.strip_suffix('\n').unwrap_or(text).split('\n') {
          self.start(here(ParagraphKind::code(said.as_deref())));
          self.text.push_str(line.trim_end_matches('\r'));
        }
      }
      MarkdownBlock::Math { text } if self.shown => {
        self.code_object(here(ParagraphKind::Body), text, "math");
      }
      MarkdownBlock::Math { text } => {
        for line in text.strip_suffix('\n').unwrap_or(text).split('\n') {
          self.start(here(ParagraphKind::Math));
          self.text.push_str(line.trim_end_matches('\r'));
        }
      }
      // A footnote is its first paragraph, which has its label, and what follows it in the footnote.
      MarkdownBlock::FootnoteDefinition { label, blocks } => {
        match ParagraphKind::footnote(&self.footnote_mark(label)) {
          head @ ParagraphKind::Footnote { label } => {
            let mut rest = blocks.as_slice();
            match rest.first() {
              Some(first) if first_paragraph(first) => {
                self.block(first, inside, Some(head));
                rest = &rest[1..];
              }
              _ => self.start(here(head)),
            }
            let inner = held(Container::Footnote(label));
            let first = blocks.len() - rest.len();
            for (index, block) in rest.iter().enumerate() {
              self.open = false;
              self.keep_before(first + index, &inner);
              self.at.push(first + index);
              self.block(block, &inner, None);
              self.at.pop();
            }
            self.open = false;
            self.keep_before(blocks.len(), &inner);
          }
          // A label no footnote is read of: what it holds is read where it stands.
          _ => {
            for block in blocks {
              self.block(block, inside, None);
            }
          }
        }
      }
      // An image written as a tag alone on its line is a block of HTML to Markdown: a paragraph of the image.
      MarkdownBlock::Html(html) => {
        if let Some(images) = Image::all_of(html) {
          self.start(here(first.unwrap_or_default()));
          for image in images {
            self.object(image, &SpanStyle::default());
          }
        } else if self.shown {
          // Read to be shown: the text the block says, as a document draws it.
          let text = crate::markdown::markdown_html_text(html.trim_end_matches('\n'));
          for line in text.split('\n') {
            self.start(here(ParagraphKind::Body));
            self.text.push_str(line.trim_end_matches('\r'));
          }
        } else if !html.trim().is_empty() {
          for line in html.trim_end().split('\n') {
            self.start(here(ParagraphKind::Html));
            self.text.push_str(line.trim_end_matches('\r'));
          }
        }
      }
      MarkdownBlock::ThematicBreak => self.start(here(ParagraphKind::Divider)),
      // A table is its cells, a paragraph each: the head's, then each row's, in the alignments of its columns.
      // One the input does not write back as it is (a line break in a cell, more cells in a row than the head
      // has) is kept as it is written, where the document is read ([`RichText::read`]).
      MarkdownBlock::Table { alignments, rows } => {
        for row in rows {
          for (column, cell) in row.cells.iter().enumerate() {
            self.start(here(ParagraphKind::Cell {
              column: u8::try_from(column).unwrap_or(u8::MAX),
              header: row.header,
              align: match alignments.get(column) {
                Some(MarkdownTableAlignment::Left) => CellAlign::Left,
                Some(MarkdownTableAlignment::Center) => CellAlign::Center,
                Some(MarkdownTableAlignment::Right) => CellAlign::Right,
                _ => CellAlign::Start,
              },
            }));
            self.sentence(cell);
          }
        }
      }
    }
    self.open = false;
  }

  /// Reads a list that stands in the blocks `inside`, its items `depth` lists in. An item is its first
  /// paragraph; a list in it is items one list deeper, and anything else it holds stands in it
  /// ([`Container::Item`]). An item that starts with what is no paragraph is an empty one that holds it.
  fn list(&mut self, ordered: bool, start: Option<u64>, items: &[MarkdownListItem], inside: &[Container], depth: u8) {
    let depth = depth.min(ParagraphKind::MAX_DEPTH);
    // What draws lists in the document's place is asked first: what it draws stands where the list would, in
    // the item the list is in.
    if let Some(draw) = self.on_list.take() {
      let said = self.text.len() + self.extra + usize::from(!self.kinds.is_empty());
      let mut counts = self.counts;
      let drawn = draw(
        &ListRead {
          ordered,
          start,
          items,
          said,
        },
        &mut counts,
      );
      self.on_list = Some(draw);
      if let Some(text) = drawn {
        self.counts = counts;
        let held = match depth.checked_sub(1) {
          Some(depth) => [inside, &[Container::Item { depth }]].concat(),
          None => inside.to_vec(),
        };
        self.view_object(ParagraphKind::within(&held, ParagraphKind::Body), &text);
        self.open = false;
        return;
      }
    }
    let item = if ordered {
      ParagraphKind::Ordered {
        depth,
        start: start.map_or(1, |start| u32::try_from(start).unwrap_or(u32::MAX)),
      }
    } else {
      ParagraphKind::Bullet { depth }
    };
    let held = [inside, &[Container::Item { depth }]].concat();
    for (place, entry) in items.iter().enumerate() {
      self.at.push(place);
      // An item that starts with `[ ]` or `[x]` is one of a checklist: its box stands for the mark.
      let mut blocks = std::borrow::Cow::Borrowed(&entry.blocks);
      let mut kind = item;
      if !ordered
        && let Some(MarkdownBlock::Paragraph(inlines)) = entry.blocks.first()
        && let Some(MarkdownInline::TaskListMarker(checked)) = inlines.first()
      {
        kind = ParagraphKind::Checklist {
          checked: *checked,
          depth,
        };
        if let Some(MarkdownBlock::Paragraph(inlines)) = blocks.to_mut().first_mut() {
          inlines.remove(0);
          if let Some(MarkdownInline::Text(text)) = inlines.first_mut() {
            *text = text.trim_start().to_owned();
          }
        }
      }
      let mut rest = blocks.as_slice();
      let paragraph = self.kinds.len();
      match rest.first() {
        Some(first) if first_paragraph(first) => {
          self.block(first, inside, Some(kind));
          rest = &rest[1..];
        }
        _ => {
          self.start(ParagraphKind::within(inside, kind));
          self.open = false;
        }
      }
      if matches!(kind, ParagraphKind::Checklist { .. }) {
        self.tasks.push((paragraph, self.counts.tasks));
        self.counts.tasks += 1;
      }
      // A definition before the item's own paragraph has no place of its own in the item: none is kept there.
      let first = blocks.len() - rest.len();
      for (index, block) in rest.iter().enumerate() {
        self.keep_before(first + index, &held);
        self.at.push(first + index);
        match block {
          MarkdownBlock::List { ordered, start, items } if depth < ParagraphKind::MAX_DEPTH => {
            self.list(*ordered, *start, items, inside, depth + 1);
          }
          block => self.block(block, &held, None),
        }
        self.at.pop();
      }
      self.keep_before(blocks.len(), &held);
      self.at.pop();
    }
  }

  /// Reads the blocks a block holds, in the blocks `inside`, and keeps the definitions that stand among them.
  fn held(&mut self, blocks: &[MarkdownBlock], inside: &[Container]) {
    for (index, block) in blocks.iter().enumerate() {
      self.keep_before(index, inside);
      self.at.push(index);
      self.block(block, inside, None);
      self.at.pop();
    }
    self.keep_before(blocks.len(), inside);
  }

  /// Keeps the definitions that stand before the block `index` of the block being read, in the blocks `inside`:
  /// each run of them an object alone in a paragraph of its own, written back as it is.
  fn keep_before(&mut self, index: usize, inside: &[Container]) {
    let definitions = self.definitions;
    if definitions.is_empty() || self.at.is_empty() {
      return;
    }
    for definition in definitions {
      if definition.before != index || definition.path != self.at {
        continue;
      }
      self.start(ParagraphKind::within(inside, ParagraphKind::Body));
      let at = self.text.len();
      self.text.push(OBJECT_CHARACTER);
      self.objects.push(InlineObject::markdown(at, definition.text.as_str()));
      self.open = false;
    }
  }

  /// What stands before a footnote's text: its label as an editor keeps it, and as a document shows it its
  /// number (`1.`), or `[^label]` where nothing refers to it.
  fn footnote_mark(&self, label: &str) -> String {
    match (self.shown, self.numbers.and_then(|numbers| numbers.get(label))) {
      (_, Some(number)) => format!("{number}."),
      (true, None) => format!("[^{label}]"),
      (false, None) => label.to_owned(),
    }
  }

  /// Puts a block of code a document shows in a paragraph of its own, as an object: its code, without the line
  /// end after it, and its language.
  fn code_object(&mut self, kind: ParagraphKind, code: &str, language: &str) {
    self.start(kind);
    let at = self.text.len();
    self.text.push(OBJECT_CHARACTER);
    let code = code.trim_end_matches('\n');
    self.extra += code.len();
    self.extra -= OBJECT_CHARACTER.len_utf8().min(self.extra);
    self.codes.push(self.counts.codes);
    self.counts.codes += 1;
    self.objects.push(InlineObject {
      kind: InlineObjectKind::Code,
      at,
      source: code.into(),
      label: language.into(),
      width: None,
      title: None,
    });
  }

  /// Puts what is drawn in place of a list of a document that is shown in a paragraph of its own, as an object:
  /// `text` is what it says.
  fn view_object(&mut self, kind: ParagraphKind, text: &str) {
    self.start(kind);
    let at = self.text.len();
    self.text.push(OBJECT_CHARACTER);
    self.objects.push(InlineObject {
      kind: InlineObjectKind::View,
      at,
      source: text.into(),
      label: "".into(),
      width: None,
      title: None,
    });
  }

  /// Keeps a block of Markdown as it is written, an object alone in a paragraph of its own.
  fn kept(&mut self, markdown: &str) {
    self.start(ParagraphKind::Body);
    let at = self.text.len();
    self.text.push(OBJECT_CHARACTER);
    self.objects.push(InlineObject::markdown(at, markdown));
  }

  /// Reads the inlines of a paragraph, a heading or a cell, in the paragraph that is open.
  fn sentence(&mut self, children: &[MarkdownInline]) {
    self.strips = self.shown && has_link(children);
    self.inlines(children, &SpanStyle::default());
    self.strips = false;
  }

  /// Reads the words of a link in `linked`, and where the document is read to be shown keeps the link.
  fn link(&mut self, destination: &str, title: &str, linked: &SpanStyle, words: impl FnOnce(&mut Self, &SpanStyle)) {
    let start = self.text.len();
    let outer = std::mem::replace(&mut self.in_link, self.shown);
    words(self, linked);
    self.in_link = outer;
    if self.shown {
      self.counts.links += 1;
      self.links.push(ReadLink {
        index: self.counts.links - 1,
        words: start..self.text.len(),
        destination: Arc::from(destination),
        title: Arc::from(title),
      });
    }
  }

  fn inlines(&mut self, children: &[MarkdownInline], style: &SpanStyle) {
    let mut style = style.clone();
    for child in children {
      match child {
        MarkdownInline::Text(text) => self.push(text, &style),
        MarkdownInline::Code(text) => self.push(text, &style.clone().code_form(CodeForm::Backticks)),
        // Shown, math in a sentence is its source between its dollars, in the type of code.
        MarkdownInline::Math(text) if self.shown => {
          self.push(&format!("${text}$"), &style.clone().code_form(CodeForm::Math));
        }
        MarkdownInline::Math(text) => self.push(text, &style.clone().code_form(CodeForm::Math)),
        MarkdownInline::Kbd(text) => self.push(text, &style.clone().code_form(CodeForm::Kbd)),
        MarkdownInline::Emphasis(children) => self.inlines(children, &style.clone().italic()),
        MarkdownInline::Strong(children) => self.inlines(children, &style.clone().bold()),
        MarkdownInline::Strikethrough(children) => self.inlines(children, &style.clone().strikethrough()),
        MarkdownInline::Link {
          destination,
          title,
          children,
        } => {
          let mut linked = style.clone().link(destination.as_str());
          if !title.is_empty() {
            linked = linked.link_title(title.as_str());
          }
          self.link(destination, title, &linked, |reader, linked| {
            reader.inlines(children, linked)
          });
        }
        MarkdownInline::WikiLink { target, words } if words.is_empty() => {
          // An empty title would leave the link with nothing to show.
          let title = self
            .wiki_title
            .and_then(|title| title(target))
            .map(|title| title.replace(['\n', '\r'], " "))
            .filter(|title| !title.trim().is_empty())
            .unwrap_or_else(|| target.clone());
          let titled = style
            .clone()
            .wiki_link(target.as_str(), WikiLink::Titled(Arc::from(title.as_str())));
          self.link(target, "", &titled, |reader, titled| reader.push(&title, titled));
        }
        MarkdownInline::WikiLink { target, words } => {
          let worded = style.clone().wiki_link(target.as_str(), WikiLink::Worded);
          self.link(target, "", &worded, |reader, worded| reader.inlines(words, worded));
        }
        MarkdownInline::Image {
          destination,
          alt,
          title,
        } => {
          let image = Image {
            source: destination.clone(),
            label: plain_inlines(alt),
            width: None,
            title: (!title.is_empty()).then(|| title.clone()),
          };
          self.object(image, &style);
        }
        MarkdownInline::Html(html) => match html.trim().to_ascii_lowercase().as_str() {
          "<u>" => style.underline = true,
          "</u>" => style.underline = false,
          _ => match Image::of_tag(html.trim()) {
            Some(image) => self.object(image, &style),
            // Shown, any other tag is the text it says: none, and a line break for `<br>`.
            None if self.shown => {
              let text = crate::markdown::markdown_html_text(html);
              if !text.is_empty() {
                self.push(&text, &style);
              }
            }
            // Any other tag, `<br>` too, is kept as it is written.
            None => self.push(html, &style.clone().code_form(CodeForm::Source)),
          },
        },
        // Shown, a reference to a footnote the document has is its number, a link to the footnote.
        MarkdownInline::FootnoteReference(label) => match self.numbers.and_then(|numbers| numbers.get(label)) {
          Some(number) => {
            let target = format!("{}{label}", super::FOOTNOTE_LINK);
            self.push(&number.to_string(), &style.clone().link(target.as_str()));
          }
          None if self.shown => self.push(&format!("[^{label}]"), &style),
          None => self.push(&format!("[^{label}]"), &style.clone().code_form(CodeForm::Source)),
        },
        MarkdownInline::SoftBreak => self.push(" ", &style),
        // A line break in the words of a link that is shown is a space: the words are one line of text.
        MarkdownInline::HardBreak if self.in_link => self.push(" ", &style),
        // A line break starts a line of the paragraph.
        MarkdownInline::HardBreak => {
          let spaces = self.spaced_breaks.pop_front().unwrap_or(false);
          self.start(ParagraphKind::Line { spaces });
        }
        MarkdownInline::TaskListMarker(checked) => self.push(if *checked { "[x] " } else { "[ ] " }, &style),
        // A tag is shown beside a range, and is no word of a document that is edited.
        MarkdownInline::Tag(text) if self.shown => self.push(text, &style.clone().code_form(CodeForm::Tag)),
        MarkdownInline::Tag(_) => {}
      }
    }
  }

  fn finish(self) -> RichText {
    // Shown, each mark the source writes is a run of its own: two keys with nothing between them are two boxes.
    if self.shown {
      let kinds = normalize_kinds(self.kinds, paragraph_ranges(&self.text).len());
      return RichText {
        objects: normalize_objects(&self.text, self.objects),
        text: self.text,
        spans: self.spans,
        paragraphs: kinds,
      };
    }
    RichText::new(self.text, self.spans, self.kinds).with_objects(self.objects)
  }
}

/// Whether a block is read as one paragraph, which an item or a footnote that starts with it is: a paragraph,
/// or images written as tags alone on their line, which are a block of HTML to Markdown.
fn first_paragraph(block: &MarkdownBlock) -> bool {
  match block {
    MarkdownBlock::Paragraph(_) => true,
    MarkdownBlock::Html(html) => Image::all_of(html).is_some(),
    _ => false,
  }
}

/// An image as a Markdown source says it.
struct Image {
  source: String,
  label: String,
  width: Option<u32>,
  title: Option<String>,
}

impl Image {
  /// The image an `<img>` tag says: its `src`, its `alt` and its `width` in pixels. `None` for any other tag,
  /// and for one with no `src`.
  fn of_tag(tag: &str) -> Option<Self> {
    let inner = tag.strip_prefix('<')?.strip_suffix('>')?;
    let inner = inner.strip_suffix('/').unwrap_or(inner);
    let name_end = inner.find(char::is_whitespace).unwrap_or(inner.len());
    if !inner[..name_end].eq_ignore_ascii_case("img") {
      return None;
    }
    let (mut source, mut label, mut width, mut title) = (None, String::new(), None, None);
    let mut rest = inner[name_end..].trim_start();
    while !rest.is_empty() {
      let name_end = rest
        .find(|ch: char| ch.is_whitespace() || ch == '=')
        .unwrap_or(rest.len());
      if name_end == 0 {
        return None;
      }
      let name = rest[..name_end].to_ascii_lowercase();
      rest = rest[name_end..].trim_start();
      let mut value = "";
      if let Some(after) = rest.strip_prefix('=') {
        let after = after.trim_start();
        let (found, left) = match after.chars().next() {
          Some(quote @ ('"' | '\'')) => {
            let end = after[1..].find(quote)?;
            (&after[1..1 + end], &after[end + 2..])
          }
          _ => {
            let end = after.find(char::is_whitespace).unwrap_or(after.len());
            (&after[..end], &after[end..])
          }
        };
        value = found;
        rest = left.trim_start();
      }
      match name.as_str() {
        "src" => source = Some(unescape_attribute(value)),
        "alt" => label = unescape_attribute(value),
        "width" => width = value.trim().trim_end_matches("px").parse().ok(),
        "title" => title = Some(unescape_attribute(value)),
        _ => {}
      }
    }
    Some(Self {
      source: source?,
      label,
      width,
      title,
    })
  }

  /// The images a block of HTML is, where it is `<img>` tags and nothing else.
  fn all_of(html: &str) -> Option<Vec<Self>> {
    let mut images = Vec::new();
    let mut rest = html.trim();
    while !rest.is_empty() {
      let end = rest.find('>')? + 1;
      images.push(Self::of_tag(&rest[..end])?);
      rest = rest[end..].trim_start();
    }
    (!images.is_empty()).then_some(images)
  }
}

/// The words of inlines without their marks: what an image's alternative text says.
fn plain_inlines(inlines: &[MarkdownInline]) -> String {
  fn walk(out: &mut String, inlines: &[MarkdownInline]) {
    for inline in inlines {
      match inline {
        MarkdownInline::Text(text)
        | MarkdownInline::Code(text)
        | MarkdownInline::Math(text)
        | MarkdownInline::Kbd(text) => out.push_str(text),
        MarkdownInline::Emphasis(children)
        | MarkdownInline::Strong(children)
        | MarkdownInline::Strikethrough(children)
        | MarkdownInline::Link { children, .. } => walk(out, children),
        MarkdownInline::WikiLink { target, words } if words.is_empty() => out.push_str(target),
        MarkdownInline::WikiLink { words, .. } => walk(out, words),
        MarkdownInline::Image { alt, .. } => walk(out, alt),
        MarkdownInline::SoftBreak | MarkdownInline::HardBreak => out.push(' '),
        MarkdownInline::Html(_)
        | MarkdownInline::FootnoteReference(_)
        | MarkdownInline::TaskListMarker(_)
        | MarkdownInline::Tag(_) => {}
      }
    }
  }
  let mut out = String::new();
  walk(&mut out, inlines);
  out
}

fn unescape_attribute(value: &str) -> String {
  value
    .replace("&quot;", "\"")
    .replace("&lt;", "<")
    .replace("&gt;", ">")
    .replace("&amp;", "&")
}

fn escape_attribute(out: &mut String, value: &str) {
  for character in value.chars() {
    match character {
      '&' => out.push_str("&amp;"),
      '"' => out.push_str("&quot;"),
      '<' => out.push_str("&lt;"),
      '>' => out.push_str("&gt;"),
      // A tag is one line of the source.
      '\n' | '\r' => out.push(' '),
      other => out.push(other),
    }
  }
}

/// Writes an object as the image Markdown reads back as it: `![label](source)`, or a tag where it has a width,
/// which Markdown has no other way to say.
fn write_object(out: &mut String, object: &InlineObject) {
  // A block kept as it was written, among words: a block of its own between them.
  if object.kind == InlineObjectKind::Markdown {
    out.push_str("\n\n");
    out.push_str(&object.source);
    out.push_str("\n\n");
    return;
  }
  if let Some(width) = object.width {
    out.push_str("<img src=\"");
    escape_attribute(out, &object.source);
    out.push_str("\" alt=\"");
    escape_attribute(out, &object.label);
    if let Some(title) = &object.title {
      out.push_str("\" title=\"");
      escape_attribute(out, title);
    }
    out.push_str(&format!("\" width=\"{width}\">"));
    return;
  }
  out.push_str("![");
  escape(out, &object.label.replace(['\n', '\r'], " "), false, 0, &[]);
  out.push_str("](");
  let source = object.source.as_ref();
  // A source with a space or a bracket in it, or none at all, is written between angle brackets.
  let pointed = source.is_empty()
    || source
      .chars()
      .any(|ch| ch.is_whitespace() || ch.is_control() || matches!(ch, '(' | ')' | '<' | '>'));
  if pointed {
    out.push('<');
  }
  for (at, character) in source.char_indices() {
    match character {
      '\\' | '<' | '>' => out.push('\\'),
      // What would read as a character reference (`&copy;`) is kept as it is written.
      '&' if reads_as_entity(&source[at..]) => out.push('\\'),
      '\n' | '\r' => {
        out.push(' ');
        continue;
      }
      _ => {}
    }
    out.push(character);
  }
  if pointed {
    out.push('>');
  }
  if let Some(title) = &object.title {
    write_title(out, title);
  }
  out.push(')');
}

/// Writes a link's or an image's title after its target: ` "title"`.
fn write_title(out: &mut String, title: &str) {
  out.push_str(" \"");
  for character in title.chars() {
    if matches!(character, '"' | '\\') {
      out.push('\\');
    }
    out.push(character);
  }
  out.push('"');
}

/// Whether `text`, which starts with `&`, starts with what Markdown reads as a character reference.
fn reads_as_entity(text: &str) -> bool {
  let body = &text[1..];
  let end = body
    .find(|ch: char| !(ch.is_ascii_alphanumeric() || ch == '#'))
    .unwrap_or(body.len());
  end > 0 && body[end..].starts_with(';')
}

/// The marks of a run in the order they nest in the source, the outermost first.
#[derive(Clone, PartialEq)]
enum Mark {
  /// A link: its target and its title.
  Link(Arc<str>, Option<Arc<str>>),
  /// A wiki link: its target, and how its words came to it.
  Wiki(Arc<str>, WikiLink),
  Bold,
  Italic,
  Strikethrough,
  Underline,
  Code(CodeForm),
}

impl Mark {
  fn of(style: &SpanStyle) -> Vec<Self> {
    let mut marks = Vec::new();
    match (&style.link, &style.wiki) {
      (Some(target), Some(wiki)) if wiki_target(target) => marks.push(Self::Wiki(target.clone(), wiki.clone())),
      (Some(target), _) => marks.push(Self::Link(target.clone(), style.link_title.clone())),
      _ => {}
    }
    for (on, mark) in [
      (style.bold, Self::Bold),
      (style.italic, Self::Italic),
      (style.strikethrough, Self::Strikethrough),
      (style.underline, Self::Underline),
      (style.code, Self::Code(style.code_form)),
    ] {
      if on {
        marks.push(mark);
      }
    }
    marks
  }

  fn open(&self, out: &mut String) {
    if let Self::Wiki(target, _) = self {
      out.push_str("[[");
      out.push_str(target);
      out.push('|');
      return;
    }
    out.push_str(match self {
      Self::Wiki(..) | Self::Link(..) => "[",
      Self::Bold => "**",
      Self::Italic => "*",
      Self::Strikethrough => "~~",
      Self::Underline => "<u>",
      Self::Code(CodeForm::Backticks) => "`",
      Self::Code(CodeForm::Math) => "$",
      Self::Code(CodeForm::Kbd) => "<kbd>",
      Self::Code(CodeForm::Source | CodeForm::Tag) => "",
    });
  }

  fn close(&self, out: &mut String) {
    match self {
      Self::Link(target, title) => {
        out.push_str("](");
        out.push_str(target);
        if let Some(title) = title {
          write_title(out, title);
        }
        out.push(')');
      }
      Self::Wiki(..) => out.push_str("]]"),
      Self::Underline => out.push_str("</u>"),
      Self::Code(CodeForm::Kbd) => out.push_str("</kbd>"),
      mark => mark.open(out),
    }
  }
}

/// Whether a link to `target` can be written as a wiki link: Markdown reads its target as it is written, up to a
/// `|`, on one line, between the brackets.
fn wiki_target(target: &str) -> bool {
  !target.trim().is_empty() && target.trim() == target && !target.contains(['|', '[', ']', '\n', '\r'])
}

/// Writes a paragraph's text with its marks. A mark opens after the white
/// space its run starts with and closes before the white space it ends with,
/// since the source's emphasis does not take in the space at its edges.
/// `objects` are the paragraph's, their bytes counted from its start: each
/// is written where its character stands.
fn write_inline(out: &mut String, text: &StyledText, objects: &[InlineObject], body: bool) {
  let mut start = 0;
  let runs: Vec<(usize, &str, Vec<Mark>)> = text
    .runs()
    .into_iter()
    .map(|(run, style)| {
      // A run of white space alone carries no mark of its own.
      let marks = if run.trim().is_empty() {
        Vec::new()
      } else {
        Mark::of(&style)
      };
      let at = start;
      start += run.len();
      (at, run, marks)
    })
    .collect();
  let mut open: Vec<Mark> = Vec::new();
  let line_start = out.len();
  for (index, (at, run, marks)) in runs.iter().enumerate() {
    let core = run.trim();
    let lead = &run[..run.len() - run.trim_start().len()];
    let core_at = at + lead.len();
    let trail = &run[run.trim_end().len()..];
    if core.is_empty() {
      // Marks that go on over the white space stay open; the others have closed before it.
      out.push_str(run);
      continue;
    }
    // A wiki link whose words are still the title it was read with is written as its target alone, the title the
    // app's to give again.
    if let [wiki @ Mark::Wiki(target, WikiLink::Titled(title))] = marks.as_slice()
      && **title == *core
      && !wiki_goes_on(&runs, index, wiki)
    {
      out.push_str(lead);
      for mark in open.drain(..).rev() {
        mark.close(out);
      }
      if out.ends_with('!') {
        out.pop();
        out.push_str("\\!");
      }
      out.push_str("[[");
      out.push_str(target);
      out.push_str("]]");
      out.push_str(trail);
      continue;
    }
    out.push_str(lead);
    let shared = open.iter().zip(marks).take_while(|(a, b)| a == b).count();
    for mark in open.drain(shared..).rev() {
      mark.close(out);
    }
    for mark in &marks[shared..] {
      // A `!` right before a link would make an image of it.
      if matches!(mark, Mark::Link(..) | Mark::Wiki(..)) && out.ends_with('!') {
        out.pop();
        out.push_str("\\!");
      }
      mark.open(out);
      open.push(mark.clone());
    }
    if matches!(marks.last(), Some(Mark::Code(_))) {
      // Code is written as it is and reads no image: an object in it is its label.
      let inside = slice_objects(objects, core_at..core_at + core.len());
      out.push_str(&text_with_labels(core, &inside));
    } else {
      escape(out, core, body && out.len() == line_start, core_at, objects);
    }
    // What the next run with text does not carry closes before this run's trailing space.
    let next = runs[index + 1..].iter().find(|(_, run, _)| !run.trim().is_empty());
    let kept = next.map_or(0, |(_, _, next)| {
      open.iter().zip(next).take_while(|(a, b)| a == b).count()
    });
    for mark in open.drain(kept..).rev() {
      mark.close(out);
    }
    out.push_str(trail);
  }
}

/// Whether the wiki link `wiki` of the run at `index` goes on into the run with text before it or after it, with
/// other marks in some of it.
fn wiki_goes_on(runs: &[(usize, &str, Vec<Mark>)], index: usize, wiki: &Mark) -> bool {
  let carries = |(_, run, marks): &&(usize, &str, Vec<Mark>)| !run.trim().is_empty() && marks.first() == Some(wiki);
  let with_text = |(_, run, _): &&(usize, &str, Vec<Mark>)| !run.trim().is_empty();
  runs[..index]
    .iter()
    .rev()
    .find(with_text)
    .is_some_and(|run| carries(&run))
    || runs[index + 1..]
      .iter()
      .find(with_text)
      .is_some_and(|run| carries(&run))
}

/// Writes `text` with what the source would read as markup escaped; at the
/// start of a body paragraph, also what would make it a heading, a quote or
/// an item. `text` starts at the byte `at` of its paragraph, whose `objects`
/// are written as images where their characters stand.
fn escape(out: &mut String, text: &str, paragraph_start: bool, at: usize, objects: &[InlineObject]) {
  if paragraph_start {
    let digits = text.chars().take_while(char::is_ascii_digit).count();
    let after = text[digits..].chars().next();
    if digits > 0 && matches!(after, Some('.' | ')')) {
      out.push_str(&text[..digits]);
      out.push('\\');
      escape(out, &text[digits..], false, at + digits, objects);
      return;
    }
    let first = text.chars().next();
    let second = text.chars().nth(1);
    if matches!(first, Some('#' | '>' | '-' | '+')) && second.is_none_or(|next| next == ' ' || next == '#') {
      out.push('\\');
    }
  }
  for (offset, character) in text.char_indices() {
    if character == OBJECT_CHARACTER
      && let Some(object) = objects.iter().find(|object| object.at == at + offset)
    {
      write_object(out, object);
      continue;
    }
    if matches!(character, '\\' | '*' | '_' | '`' | '[' | ']' | '<' | '~') {
      out.push('\\');
    }
    out.push(character);
  }
}

/// A definition of a link, or a run of them on lines one after the other, kept as it is written: one that is
/// not inlined, as no link uses it or it defines its label again.
#[derive(Clone, Debug, PartialEq, Eq)]
struct KeptDefinition {
  /// The blocks it stands in, from the document's: the place of each among the blocks of the one that holds it
  /// (a list holds its items, an item its blocks). None where it stands in no block.
  path: Vec<usize>,
  /// The place, among the blocks it stands with, of the block it is written before: how many they are where it is
  /// written after them all.
  before: usize,
  /// Where it ends in the source.
  end: usize,
  /// What it says, as it is written where no block holds it.
  text: String,
}

/// Where what is written at the byte `at` of a source stands among the blocks at `places`: the blocks it stands
/// in, and the block it is written before ([`KeptDefinition::path`], [`KeptDefinition::before`]). With them,
/// whether it is written in a block that holds no blocks: in the words of a paragraph, the lines of code.
fn stands(mut places: &[Place], at: usize) -> (Vec<usize>, usize, bool) {
  let mut path = Vec::new();
  loop {
    let before = places.partition_point(|place| place.range.start <= at);
    match before.checked_sub(1).map(|index| (index, &places[index])) {
      Some((index, place)) if place.holds && at < place.range.end => {
        path.push(index);
        places = &place.held;
      }
      Some((_, place)) => return (path, before, at < place.range.end),
      None => return (path, before, false),
    }
  }
}

/// What a definition written at `range` of `source` says. In a block (`held`), its lines after the first are
/// without what the blocks start their lines with (a quote's `>`, the room of an item): as many characters of
/// them as stand before the definition on its first line.
fn definition_text(source: &str, range: &std::ops::Range<usize>, held: bool) -> String {
  let text = source[range.clone()].trim_end();
  if !held || !text.contains('\n') {
    return text.to_owned();
  }
  let line = source[..range.start].rfind('\n').map_or(0, |at| at + 1);
  let lead = source[line..range.start].chars().count();
  let mut said = String::with_capacity(text.len());
  for (index, mut line) in text.split('\n').enumerate() {
    if index > 0 {
      said.push('\n');
      for _ in 0..lead {
        match line.strip_prefix([' ', '\t', '>']) {
          Some(rest) => line = rest,
          None => break,
        }
      }
    }
    said.push_str(line);
  }
  said
}

/// A label no link of a document refers to: characters of the private use area, which no source writes.
const UNUSED_LABEL: &str = "\u{E000}lurq\u{E000}";

/// `source` with the definition written at `range` defining a label nothing refers to: what the source reads as
/// where no link uses the definition. The definition stays one, so what it stands between stays apart (two lists
/// with a definition between them are two). Without the definition where its label is not found.
fn relabelled(source: &str, range: &std::ops::Range<usize>) -> String {
  let (before, after) = (&source[..range.start], &source[range.end..]);
  let label_end = source[range.clone()].strip_prefix('[').and_then(|rest| {
    let mut escaped = false;
    rest.char_indices().find_map(|(at, character)| {
      let ends = character == ']' && !escaped;
      escaped = character == '\\' && !escaped;
      ends.then_some(at)
    })
  });
  match label_end {
    Some(end) => format!(
      "{before}[{UNUSED_LABEL}{}{after}",
      &source[range.start + 1 + end..range.end]
    ),
    None => format!("{before}{after}"),
  }
}

/// The definitions of links of `source` that are kept as they are written, in its order, and those a link uses,
/// as they are written, a line each. `blocks`, `places` and `definitions` are what the source reads as.
fn sort_definitions(
  source: &str,
  options: MarkdownOptions,
  blocks: &[MarkdownBlock],
  places: &[Place],
  definitions: &[Definition],
) -> (Vec<KeptDefinition>, String) {
  // A definition no link uses is one the source reads the same with another label in it; one that defines its
  // label again is read past, and no link uses it.
  let (used, unused): (Vec<_>, Vec<_>) = definitions
    .iter()
    .filter(|definition| source.get(definition.range.clone()).is_some())
    .partition(|definition| {
      !definition.again
        && !same_blocks(
          blocks,
          &parse_markdown_with(&relabelled(source, &definition.range), options).blocks,
        )
    });
  let link_definitions = used
    .into_iter()
    .map(|definition| source[definition.range.clone()].trim_end().to_owned())
    .collect::<Vec<_>>()
    .join("\n");
  let mut kept: Vec<KeptDefinition> = Vec::new();
  let mut last_start = 0;
  for definition in unused {
    let range = &definition.range;
    let (path, before, in_words) = stands(places, range.start);
    // A label found defined again by reading the source with the first blanked, where the source has the words
    // of a block: it is those words, and no definition.
    if definition.again && in_words {
      continue;
    }
    // On the next line, among the same blocks: one run. Where no block holds it, as the source writes it, the
    // spaces between its lines too.
    if let Some(last) = kept.last_mut()
      && last.path == path
      && last.before == before
      && last.end <= range.start
    {
      let between = &source[last.end..range.start];
      let one_line = between.matches('\n').count() <= 1;
      if path.is_empty() && one_line && between.trim().is_empty() {
        last.text = source[last_start..range.end].trim_end().to_owned();
        last.end = range.end;
        continue;
      }
      if !path.is_empty() && one_line && between.trim_matches([' ', '\t', '\r', '\n', '>']).is_empty() {
        last.text.push('\n');
        last.text.push_str(&definition_text(source, range, true));
        last.end = range.end;
        continue;
      }
    }
    last_start = range.start;
    kept.push(KeptDefinition {
      text: definition_text(source, range, !path.is_empty()),
      path,
      before,
      end: range.end,
    });
  }
  (kept, link_definitions)
}

/// What tells whether a block of a source is read as it is written back.
struct Check {
  options: MarkdownOptions,
  /// A definition for each footnote of the source, which a block that refers to one is read with: a reference
  /// with no definition is text.
  footnotes: String,
  /// How many blocks `footnotes` is.
  footnote_count: usize,
  /// The source's definitions of links that a link uses, which a block kept as it is written refers to.
  link_definitions: String,
  /// The source's definitions of links that are not inlined (no link uses them, or they define a label again):
  /// each run of them on lines one after the other, kept as it is written where it stands (a parse of the source
  /// has none of them).
  kept_definitions: Vec<KeptDefinition>,
  /// Where each line break of the source is, and whether it is written as spaces.
  hard_breaks: Vec<(usize, bool)>,
}

impl Check {
  fn new(
    source: &str,
    options: MarkdownOptions,
    blocks: &[MarkdownBlock],
    places: &[Place],
    definitions: &[Definition],
  ) -> Self {
    let labels: Vec<&str> = blocks
      .iter()
      .filter_map(|block| match block {
        MarkdownBlock::FootnoteDefinition { label, .. } => Some(label.as_str()),
        _ => None,
      })
      .collect();
    let footnotes = labels.iter().map(|label| format!("\n\n[^{label}]: .")).collect();
    let (kept_definitions, link_definitions) = sort_definitions(source, options, blocks, places, definitions);
    Self {
      options,
      footnotes,
      footnote_count: labels.len(),
      link_definitions,
      kept_definitions,
      hard_breaks: hard_breaks(source, options),
    }
  }

  /// The block of the document that holds a definition `written`, what was written of the document, does not
  /// have where the source had it: among the same blocks, before the same block, saying the same. None where
  /// each definition kept in a block stands in `written` as it stood.
  fn block_that_loses_a_definition(&self, written: &str) -> Option<usize> {
    if self
      .kept_definitions
      .iter()
      .all(|definition| definition.path.is_empty())
    {
      return None;
    }
    let again = parse_markdown_ranged(written, self.options);
    let (stand, _) = sort_definitions(
      written,
      self.options,
      &again.document.blocks,
      &again.places,
      &again.definitions,
    );
    self
      .kept_definitions
      .iter()
      .filter(|definition| !definition.path.is_empty())
      .find(|definition| {
        !stand.iter().any(|stands| {
          stands.path == definition.path && stands.before == definition.before && stands.text == definition.text
        })
      })
      .and_then(|definition| definition.path.first().copied())
  }

  /// Whether `block`, read as an input holds it, is written back as a block that reads as it.
  fn reads_back(&self, block: &MarkdownBlock, wiki_title: Option<TitleOf<'_>>) -> bool {
    let mut reader = Reader {
      wiki_title,
      ..Reader::default()
    };
    reader.block(block, &[], None);
    let written = reader.finish().to_markdown() + &self.footnotes;
    let again = parse_markdown_with(&written, self.options).blocks;
    let again = &again[..again.len().saturating_sub(self.footnote_count)];
    same_blocks(std::slice::from_ref(block), again)
  }

  /// How a block kept as it is written is written: its source, with the definitions of the links of the document
  /// where it refers to one.
  fn as_written(&self, source: &str, block: &MarkdownBlock) -> String {
    let source = source.trim_end();
    if self.link_definitions.is_empty() {
      return source.to_owned();
    }
    let alone = parse_markdown_with(&(source.to_owned() + &self.footnotes), self.options).blocks;
    let alone = &alone[..alone.len().saturating_sub(self.footnote_count)];
    if same_blocks(std::slice::from_ref(block), alone) {
      return source.to_owned();
    }
    format!("{source}\n\n{}", self.link_definitions)
  }
}

/// Whether two documents' blocks read the same: see [`RichText::keeps`].
fn same_blocks(a: &[MarkdownBlock], b: &[MarkdownBlock]) -> bool {
  canonical_blocks(a) == canonical_blocks(b)
}

/// Blocks in the one form of what reads the same: a soft break is a space, neighbouring runs of text are one, an
/// indented block of code is a fenced one with no language, a block of HTML has no line end after it, and an
/// image's tag is the image it says.
fn canonical_blocks(blocks: &[MarkdownBlock]) -> Vec<MarkdownBlock> {
  blocks.iter().map(canonical_block).collect()
}

fn canonical_block(block: &MarkdownBlock) -> MarkdownBlock {
  match block {
    MarkdownBlock::Paragraph(inlines) => MarkdownBlock::Paragraph(canonical_inlines(inlines)),
    MarkdownBlock::Heading { level, children } => MarkdownBlock::Heading {
      level: *level,
      children: canonical_inlines(children),
    },
    MarkdownBlock::BlockQuote(blocks) => MarkdownBlock::BlockQuote(canonical_blocks(blocks)),
    MarkdownBlock::Admonition { kind, blocks } => MarkdownBlock::Admonition {
      kind: *kind,
      blocks: canonical_blocks(blocks),
    },
    MarkdownBlock::Details { summary, open, blocks } => MarkdownBlock::Details {
      summary: summary.clone(),
      open: *open,
      blocks: canonical_blocks(blocks),
    },
    MarkdownBlock::List { ordered, start, items } => MarkdownBlock::List {
      ordered: *ordered,
      start: *start,
      items: items
        .iter()
        .map(|item| MarkdownListItem::new(canonical_blocks(&item.blocks)))
        .collect(),
    },
    MarkdownBlock::Table { alignments, rows } => MarkdownBlock::Table {
      alignments: alignments.clone(),
      rows: rows
        .iter()
        .map(|row| {
          MarkdownTableRow::new(
            row.header,
            row.cells.iter().map(|cell| canonical_inlines(cell)).collect(),
          )
        })
        .collect(),
    },
    // A block of code at the end of a source with no line end after it has none after its text: it is the same.
    MarkdownBlock::CodeBlock { kind, text } => MarkdownBlock::CodeBlock {
      kind: match kind {
        MarkdownCodeBlockKind::Indented => MarkdownCodeBlockKind::fenced(None),
        kind => kind.clone(),
      },
      text: if text.is_empty() || text.ends_with('\n') {
        text.clone()
      } else {
        format!("{text}\n")
      },
    },
    MarkdownBlock::FootnoteDefinition { label, blocks } => MarkdownBlock::FootnoteDefinition {
      label: label.clone(),
      blocks: canonical_blocks(blocks),
    },
    MarkdownBlock::Html(html) => MarkdownBlock::Html(canonical_html(html.trim_end())),
    other => other.clone(),
  }
}

fn canonical_inlines(inlines: &[MarkdownInline]) -> Vec<MarkdownInline> {
  let mut out: Vec<MarkdownInline> = Vec::with_capacity(inlines.len());
  for inline in inlines {
    let inline = match inline {
      MarkdownInline::SoftBreak => MarkdownInline::Text(" ".to_owned()),
      MarkdownInline::Emphasis(children) => MarkdownInline::Emphasis(canonical_inlines(children)),
      MarkdownInline::Strong(children) => MarkdownInline::Strong(canonical_inlines(children)),
      MarkdownInline::Strikethrough(children) => MarkdownInline::Strikethrough(canonical_inlines(children)),
      MarkdownInline::Link {
        destination,
        title,
        children,
      } => MarkdownInline::Link {
        destination: destination.clone(),
        title: title.clone(),
        children: canonical_inlines(children),
      },
      MarkdownInline::WikiLink { target, words } => MarkdownInline::WikiLink {
        target: target.clone(),
        words: canonical_inlines(words),
      },
      MarkdownInline::Image {
        destination,
        title,
        alt,
      } => MarkdownInline::Image {
        destination: destination.clone(),
        title: title.clone(),
        alt: canonical_inlines(alt),
      },
      MarkdownInline::Html(html) => MarkdownInline::Html(canonical_html(html)),
      other => other.clone(),
    };
    if let (Some(MarkdownInline::Text(last)), MarkdownInline::Text(next)) = (out.last_mut(), &inline) {
      last.push_str(next);
      continue;
    }
    out.push(inline);
  }
  out
}

/// A tag of an image as the image it says, whatever the order and the quotes of its attributes; any other HTML as
/// it is.
fn canonical_html(html: &str) -> String {
  match Image::all_of(html) {
    Some(images) => images
      .iter()
      .map(|image| {
        format!(
          "<img {:?} {:?} {:?} {:?}>",
          image.source, image.label, image.width, image.title
        )
      })
      .collect(),
    None => html.to_owned(),
  }
}

#[cfg(test)]
#[path = "../../../tests/input/text_input/rich_text_markdown.rs"]
mod tests;

#[cfg(test)]
#[path = "../../../tests/input/text_input/rich_text_objects.rs"]
mod object_tests;

#[cfg(test)]
#[path = "../../../tests/input/text_input/rich_text_wiki_links.rs"]
mod wiki_link_tests;

#[cfg(test)]
#[path = "../../../tests/input/text_input/rich_text_round_trip.rs"]
mod round_trip_tests;

#[cfg(test)]
#[path = "../../../tests/input/text_input/rich_text_tables.rs"]
mod table_tests;

#[cfg(test)]
#[path = "../../../tests/input/text_input/rich_text_notes.rs"]
mod note_tests;

#[cfg(test)]
#[path = "../../../tests/input/text_input/rich_text_nested.rs"]
mod nested_tests;

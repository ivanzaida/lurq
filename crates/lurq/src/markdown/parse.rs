use pulldown_cmark::{
  Alignment as CmarkAlignment, BlockQuoteKind, CodeBlockKind, Event, HeadingLevel, LinkType, Options, Parser, Tag,
  TagEnd,
};

use super::{
  MarkdownAdmonitionKind, MarkdownBlock, MarkdownCodeBlockKind, MarkdownDocument, MarkdownHeadingLevel, MarkdownInline,
  MarkdownListItem, MarkdownTableAlignment, MarkdownTableRow, rich_text::markdown_html_text,
};

pub fn parse_markdown(source: &str) -> MarkdownDocument {
  parse_markdown_with(source, MarkdownOptions::new())
}

/// What Markdown reads beside CommonMark and GitHub's tables, strikethrough, task lists, footnotes, math and
/// admonitions, which it always reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MarkdownOptions {
  wiki_links: bool,
}

impl MarkdownOptions {
  pub fn new() -> Self {
    Self::default()
  }

  /// Whether `[[target]]` and `[[target|words]]` are wiki links ([`MarkdownInline::WikiLink`]) and not text.
  pub fn wiki_links(mut self, wiki_links: bool) -> Self {
    self.wiki_links = wiki_links;
    self
  }
}

/// `source` read as [`parse_markdown`] reads it, with what `options` adds.
pub fn parse_markdown_with(source: &str, options: MarkdownOptions) -> MarkdownDocument {
  MarkdownParser::new().parse(source, options)
}

/// What pulldown-cmark is asked to read for `read`.
fn pulldown_options(read: MarkdownOptions) -> Options {
  let mut options = Options::empty();
  if read.wiki_links {
    options.insert(Options::ENABLE_WIKILINKS);
  }
  options.insert(Options::ENABLE_TABLES);
  options.insert(Options::ENABLE_STRIKETHROUGH);
  options.insert(Options::ENABLE_TASKLISTS);
  options.insert(Options::ENABLE_FOOTNOTES);
  options.insert(Options::ENABLE_MATH);
  // GitHub's admonitions: `> [!NOTE]` and the rest.
  options.insert(Options::ENABLE_GFM);
  options
}

/// A source read with where its blocks and its definitions of links are written: what writes a document back
/// as it was read ([`RichText`](crate::components::RichText)) asks.
pub(crate) struct Ranged {
  pub(crate) document: MarkdownDocument,
  /// The bytes of the source each of the document's [`MarkdownDocument::blocks`] was read from, one range for a
  /// block, in their order, each from the start of its line. A `<details>` element is the bytes from its opening
  /// tag to its closing one.
  pub(crate) ranges: Vec<std::ops::Range<usize>>,
  /// Where each of the document's blocks is written, and the blocks it holds.
  pub(crate) places: Vec<Place>,
  /// Every definition of a link (`[label]: destination`) in the source, in its order.
  pub(crate) definitions: Vec<Definition>,
}

/// Where a block of a document is written.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Place {
  /// The bytes of the source the block was read from.
  pub(crate) range: std::ops::Range<usize>,
  /// Whether the block holds blocks: a quote, a note, a `<details>` block, a footnote, a list and an item of one.
  pub(crate) holds: bool,
  /// Where each block it holds is written. A list holds its items, and an item its blocks.
  pub(crate) held: Vec<Place>,
  /// Whether the block is a `<details>` block written with more than is read of it: its tag says more than
  /// `open`, its summary's tag says anything, it has no summary, or nothing closes it. Written from what is read
  /// of it, it would not be the block it was.
  pub(crate) more: bool,
}

impl Place {
  /// The place of a block that holds the blocks at `held`.
  fn holding(held: Vec<Place>) -> Self {
    Self {
      holds: true,
      held,
      ..Self::default()
    }
  }

  /// Whether the block, or a block in it, is written with more than is read of it.
  pub(crate) fn says_more(&self) -> bool {
    self.more || self.held.iter().any(Self::says_more)
  }

  /// The place with each byte of it where `written` says the byte is written.
  fn written(self, written: &impl Fn(usize) -> usize) -> Self {
    Self {
      range: written(self.range.start)..written(self.range.end),
      held: self.held.into_iter().map(|held| held.written(written)).collect(),
      ..self
    }
  }
}

/// A definition of a link in a source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Definition {
  /// The bytes of the source it is written in.
  pub(crate) range: std::ops::Range<usize>,
  /// Whether its label was defined before it: Markdown reads past it, and no link uses it.
  pub(crate) again: bool,
}

/// `source` read as [`parse_markdown_with`] reads it with `read`, with where it is written ([`Ranged`]).
pub(crate) fn parse_markdown_ranged(source: &str, read: MarkdownOptions) -> Ranged {
  let mut parser = MarkdownParser::new();
  parser.finds_definitions = true;
  let document = parser.read(source, read);
  // A block starts at its line's start: the spaces before it are its own, as an indented block of code's are,
  // which the parser starts at its text.
  let mut ranges: Vec<_> = parser.places.iter().map(|place| place.range.clone()).collect();
  let mut before = 0;
  for range in &mut ranges {
    let line = source[..range.start].trim_end_matches([' ', '\t']).len();
    if line >= before && (line == 0 || source[..line].ends_with('\n')) {
      range.start = line;
    }
    before = range.end;
  }
  let mut definitions = parser.definitions;
  definitions.sort_by_key(|definition| definition.range.start);
  Ranged {
    document,
    ranges,
    places: parser.places,
    definitions,
  }
}

/// Where each line break (a hard break) of `source` is written, as [`parse_markdown_with`] reads it with `read`,
/// in its order, and whether it is written as spaces at the end of its line rather than a `\`.
pub(crate) fn hard_breaks(source: &str, read: MarkdownOptions) -> Vec<(usize, bool)> {
  Parser::new_ext(source, pulldown_options(read))
    .into_offset_iter()
    .filter(|(event, _)| matches!(event, Event::HardBreak))
    .map(|(_, range)| (range.start, !source[range.start..].starts_with('\\')))
    .collect()
}

/// How many times a source is read again for the definitions of a label that is defined more than once: each
/// reading finds the next of each label.
const DEFINITION_PASSES: usize = 32;

/// Every definition of a link in `source`. `first` are those pulldown-cmark gives, the first of each label; one
/// that defines a label again it reads past and does not give, so the source is read again with those found so
/// far blanked, until a reading finds none.
fn definitions_of(source: &str, options: Options, first: Vec<std::ops::Range<usize>>) -> Vec<Definition> {
  let mut found: Vec<Definition> = Vec::new();
  let mut blanked = source.to_owned();
  let mut new = first;
  for pass in 0..DEFINITION_PASSES {
    if new.is_empty() {
      break;
    }
    for range in &new {
      blank(&mut blanked, range);
    }
    found.extend(new.drain(..).map(|range| Definition { range, again: pass > 0 }));
    let mut parser = Parser::new_ext(&blanked, options);
    parser.by_ref().for_each(drop);
    new = parser
      .reference_definitions()
      .iter()
      .map(|(_, definition)| definition.span.clone())
      .filter(|span| source.is_char_boundary(span.start) && source.is_char_boundary(span.end))
      .collect();
  }
  found
}

/// Puts spaces in place of `range` of `text`, byte for byte, so that what is written there is read as nothing and
/// every other byte stays where it is. A line end is kept, and after it what the blocks the range stands in
/// start their lines with (a quote's `>`, the room of an item), so that the lines after it stay in their blocks.
fn blank(text: &mut String, range: &std::ops::Range<usize>) {
  let mut blanked = String::with_capacity(range.len());
  let mut line_start = false;
  for character in text[range.clone()].chars() {
    if character == '\n' {
      blanked.push('\n');
      line_start = true;
    } else if line_start && matches!(character, ' ' | '\t' | '>') {
      blanked.push(character);
    } else {
      line_start = false;
      blanked.extend(std::iter::repeat_n(' ', character.len_utf8()));
    }
  }
  text.replace_range(range.clone(), &blanked);
}

struct MarkdownParser {
  frames: Vec<Frame>,
  /// What is read beside CommonMark: what a `<details>` block written with no blank lines is read with too.
  options: MarkdownOptions,
  /// Where the block of the document being read starts in the source, while one is.
  top_start: Option<usize>,
  /// Where the event being read starts in the source.
  event_start: usize,
  /// Where the event being read ends in the source.
  event_end: usize,
  /// Where each block of the document is written, once it is read.
  places: Vec<Place>,
  /// Whether the definitions of links are found too: what writes the document back asks.
  finds_definitions: bool,
  /// The definitions of links of the source, where they are found.
  definitions: Vec<Definition>,
}

/// What is being read. A frame that holds blocks has where each of them is written beside them (`places`), one
/// for a block; a list has where each of its items is.
enum Frame {
  Document {
    blocks: Vec<MarkdownBlock>,
    places: Vec<Place>,
  },
  Paragraph {
    inlines: Vec<MarkdownInline>,
  },
  Heading {
    level: MarkdownHeadingLevel,
    inlines: Vec<MarkdownInline>,
  },
  BlockQuote {
    blocks: Vec<MarkdownBlock>,
    places: Vec<Place>,
  },
  Admonition {
    kind: MarkdownAdmonitionKind,
    blocks: Vec<MarkdownBlock>,
    places: Vec<Place>,
  },
  /// A `<details>` element, open from its HTML block to the one that closes it.
  Details {
    summary: Option<String>,
    open: bool,
    blocks: Vec<MarkdownBlock>,
    places: Vec<Place>,
    /// Where its opening tag is written.
    start: usize,
    /// Whether its tags say more than is read of them: see [`Place::more`].
    more: bool,
  },
  /// A `<kbd>` element, from its opening tag to its closing one: its words.
  Kbd {
    text: String,
  },
  /// A `<tag>` element, from its opening tag to its closing one: its words.
  Tag {
    text: String,
  },
  FootnoteDefinition {
    label: String,
    blocks: Vec<MarkdownBlock>,
    places: Vec<Place>,
  },
  List {
    ordered: bool,
    start: Option<u64>,
    items: Vec<MarkdownListItem>,
    places: Vec<Place>,
  },
  Table {
    alignments: Vec<MarkdownTableAlignment>,
    rows: Vec<MarkdownTableRow>,
  },
  TableHead {
    cells: Vec<Vec<MarkdownInline>>,
    rows: Vec<MarkdownTableRow>,
  },
  TableRow {
    cells: Vec<Vec<MarkdownInline>>,
  },
  TableCell {
    inlines: Vec<MarkdownInline>,
  },
  Item {
    blocks: Vec<MarkdownBlock>,
    places: Vec<Place>,
  },
  CodeBlock {
    kind: MarkdownCodeBlockKind,
    text: String,
  },
  /// A block of HTML: its text, and where each piece of it is written, the byte of the text and the byte of the
  /// source it is read from.
  HtmlBlock {
    text: String,
    pieces: Vec<(usize, usize)>,
  },
  Emphasis {
    inlines: Vec<MarkdownInline>,
  },
  Strong {
    inlines: Vec<MarkdownInline>,
  },
  Strikethrough {
    inlines: Vec<MarkdownInline>,
  },
  Link {
    destination: String,
    title: String,
    inlines: Vec<MarkdownInline>,
  },
  /// A wiki link, and whether it was given its words after a `|`.
  WikiLink {
    target: String,
    piped: bool,
    inlines: Vec<MarkdownInline>,
  },
  Image {
    destination: String,
    title: String,
    inlines: Vec<MarkdownInline>,
  },
}

impl MarkdownParser {
  fn new() -> Self {
    Self {
      frames: vec![Frame::Document {
        blocks: Vec::new(),
        places: Vec::new(),
      }],
      options: MarkdownOptions::new(),
      top_start: None,
      event_start: 0,
      event_end: 0,
      places: Vec::new(),
      finds_definitions: false,
      definitions: Vec::new(),
    }
  }

  fn parse(mut self, source: &str, read: MarkdownOptions) -> MarkdownDocument {
    self.read(source, read)
  }

  fn read(&mut self, source: &str, read: MarkdownOptions) -> MarkdownDocument {
    self.options = read;
    let mut events = Parser::new_ext(source, pulldown_options(read)).into_offset_iter();
    for (event, range) in events.by_ref() {
      // An event read at the document's level starts a block of it.
      if self.frames.len() == 1 && self.top_start.is_none() {
        self.top_start = Some(range.start);
      }
      self.event_start = range.start;
      self.event_end = range.end;
      self.push_event(event);
      if self.frames.len() == 1 {
        self.top_start = None;
      }
    }
    // A `<details>` that nothing closes holds what follows it to the end: the document is never lost for it.
    while self.frames.len() > 1 {
      self.end_open_frame();
    }
    if self.finds_definitions {
      let first = events
        .reference_definitions()
        .iter()
        .map(|(_, definition)| definition.span.clone())
        .collect();
      self
        .definitions
        .extend(definitions_of(source, pulldown_options(read), first));
    }

    match self.frames.pop() {
      Some(Frame::Document { blocks, places }) => {
        self.places = places;
        MarkdownDocument::new(blocks)
      }
      _ => MarkdownDocument::default(),
    }
  }

  fn push_event(&mut self, event: Event<'_>) {
    match event {
      Event::Start(tag) => self.start_tag(tag),
      Event::End(tag) => self.end_tag(tag),
      Event::Text(text) => self.push_text(&text),
      Event::Code(code) => self.push_inline(MarkdownInline::Code(code.to_string())),
      Event::Html(html) | Event::InlineHtml(html) => self.push_html(&html),
      Event::FootnoteReference(label) => self.push_inline(MarkdownInline::FootnoteReference(label.to_string())),
      Event::SoftBreak => self.push_inline(MarkdownInline::SoftBreak),
      Event::HardBreak => self.push_inline(MarkdownInline::HardBreak),
      Event::Rule => self.push_block(MarkdownBlock::ThematicBreak),
      Event::TaskListMarker(checked) => self.push_inline(MarkdownInline::TaskListMarker(checked)),
      Event::InlineMath(math) => self.push_inline(MarkdownInline::Math(math.to_string())),
      Event::DisplayMath(math) => self.push_display_math(&math),
    }
  }

  fn start_tag(&mut self, tag: Tag<'_>) {
    match tag {
      Tag::Paragraph => self.frames.push(Frame::Paragraph { inlines: Vec::new() }),
      Tag::Heading { level, .. } => self.frames.push(Frame::Heading {
        level: heading_level(level),
        inlines: Vec::new(),
      }),
      Tag::BlockQuote(Some(kind)) => self.frames.push(Frame::Admonition {
        kind: admonition_kind(kind),
        blocks: Vec::new(),
        places: Vec::new(),
      }),
      Tag::BlockQuote(None) => self.frames.push(Frame::BlockQuote {
        blocks: Vec::new(),
        places: Vec::new(),
      }),
      Tag::FootnoteDefinition(label) => self.frames.push(Frame::FootnoteDefinition {
        label: label.to_string(),
        blocks: Vec::new(),
        places: Vec::new(),
      }),
      Tag::CodeBlock(kind) => self.frames.push(Frame::CodeBlock {
        kind: code_block_kind(kind),
        text: String::new(),
      }),
      Tag::HtmlBlock => self.frames.push(Frame::HtmlBlock {
        text: String::new(),
        pieces: Vec::new(),
      }),
      Tag::Table(alignments) => self.frames.push(Frame::Table {
        alignments: alignments.into_iter().map(table_alignment).collect(),
        rows: Vec::new(),
      }),
      Tag::TableHead => self.frames.push(Frame::TableHead {
        cells: Vec::new(),
        rows: Vec::new(),
      }),
      Tag::TableRow => self.frames.push(Frame::TableRow { cells: Vec::new() }),
      Tag::TableCell => self.frames.push(Frame::TableCell { inlines: Vec::new() }),
      Tag::List(start) => self.frames.push(Frame::List {
        ordered: start.is_some(),
        start,
        items: Vec::new(),
        places: Vec::new(),
      }),
      Tag::Item => self.frames.push(Frame::Item {
        blocks: Vec::new(),
        places: Vec::new(),
      }),
      Tag::Emphasis => self.frames.push(Frame::Emphasis { inlines: Vec::new() }),
      Tag::Strong => self.frames.push(Frame::Strong { inlines: Vec::new() }),
      Tag::Strikethrough => self.frames.push(Frame::Strikethrough { inlines: Vec::new() }),
      Tag::Link {
        link_type: LinkType::WikiLink { has_pothole },
        dest_url,
        ..
      } => self.frames.push(Frame::WikiLink {
        target: dest_url.to_string(),
        piped: has_pothole,
        inlines: Vec::new(),
      }),
      Tag::Link {
        link_type,
        dest_url,
        title,
        ..
      } => self.frames.push(Frame::Link {
        // An email autolink (`<a@b.c>`) is a `mailto:` link, as in HTML.
        destination: if link_type == LinkType::Email && !dest_url.starts_with("mailto:") {
          format!("mailto:{dest_url}")
        } else {
          dest_url.to_string()
        },
        title: title.to_string(),
        inlines: Vec::new(),
      }),
      Tag::Image { dest_url, title, .. } => self.frames.push(Frame::Image {
        destination: dest_url.to_string(),
        title: title.to_string(),
        inlines: Vec::new(),
      }),
      _ => {}
    }
  }

  fn end_tag(&mut self, tag: TagEnd) {
    match tag {
      TagEnd::Paragraph => self.close_paragraph(),
      TagEnd::Heading(_) => self.close_heading(),
      TagEnd::BlockQuote(_) => self.close_blockquote(),
      TagEnd::FootnoteDefinition => self.close_footnote_definition(),
      TagEnd::CodeBlock => self.close_code_block(),
      TagEnd::HtmlBlock => self.close_html_block(),
      TagEnd::Table => self.close_table(),
      TagEnd::TableHead => self.close_table_head(),
      TagEnd::TableRow => self.close_table_row(),
      TagEnd::TableCell => self.close_table_cell(),
      TagEnd::List(_) => self.close_list(),
      TagEnd::Item => self.close_item(),
      TagEnd::Emphasis => self.close_emphasis(),
      TagEnd::Strong => self.close_strong(),
      TagEnd::Strikethrough => self.close_strikethrough(),
      TagEnd::Link => self.close_link(),
      TagEnd::Image => self.close_image(),
      _ => {}
    }
  }

  fn close_paragraph(&mut self) {
    if let Some(Frame::Paragraph { inlines }) = self.frames.pop() {
      if inlines.is_empty() {
        return;
      }
      self.push_block(MarkdownBlock::Paragraph(inlines));
    }
  }

  fn close_heading(&mut self) {
    if let Some(Frame::Heading { level, inlines }) = self.frames.pop() {
      self.push_block(MarkdownBlock::Heading {
        level,
        children: inlines,
      });
    }
  }

  /// A `<details>` left open in what is being closed ends with it.
  fn end_open_details(&mut self) {
    while matches!(self.frames.last(), Some(Frame::Details { .. })) {
      self.end_open_frame();
    }
  }

  fn close_blockquote(&mut self) {
    self.end_open_details();
    match self.frames.pop() {
      Some(Frame::BlockQuote { blocks, places }) => {
        self.push_placed(MarkdownBlock::BlockQuote(blocks), None, Place::holding(places))
      }
      Some(Frame::Admonition { kind, blocks, places }) => {
        self.push_placed(MarkdownBlock::Admonition { kind, blocks }, None, Place::holding(places))
      }
      Some(other) => self.frames.push(other),
      None => {}
    }
  }

  fn close_footnote_definition(&mut self) {
    self.end_open_details();
    if let Some(Frame::FootnoteDefinition { label, blocks, places }) = self.frames.pop() {
      self.push_placed(
        MarkdownBlock::FootnoteDefinition { label, blocks },
        None,
        Place::holding(places),
      );
    }
  }

  fn close_code_block(&mut self) {
    if let Some(Frame::CodeBlock { kind, text }) = self.frames.pop() {
      self.push_block(MarkdownBlock::CodeBlock { kind, text });
    }
  }

  /// An HTML block: a `<details>` opens what the blocks after it go into, a `</details>` closes the one it stands
  /// in, and a `<summary>` names it; any other is a block of its own. What stands beside those tags in their
  /// block of HTML (a block written with no blank line after its summary, as `<details>`, its summary, a line of
  /// text and `</details>` on lines one after the other) is read as Markdown, as what stands between them after
  /// a blank line is. A `<summary>` or a `</details>` of no block that is open is HTML as it is written.
  fn close_html_block(&mut self) {
    let Some(Frame::HtmlBlock { text, pieces }) = self.frames.pop() else {
      return;
    };
    let whole_end = self.event_end;
    // Where a byte of the block's text is written in the source.
    let written = |at: usize| {
      let piece = pieces.partition_point(|(of_text, _)| *of_text <= at);
      match piece.checked_sub(1).and_then(|piece| pieces.get(piece)) {
        Some((of_text, of_source)) => of_source + (at - of_text),
        None => whole_end,
      }
    };
    let mut at = 0;
    // Whether a tag of a `<details>` block was read in this block of HTML.
    let mut tagged = false;
    loop {
      let trimmed = text[at..].trim_start();
      if trimmed.is_empty() {
        break;
      }
      let start = text.len() - trimmed.len();
      let inside = matches!(self.frames.last(), Some(Frame::Details { .. }));
      let unnamed = matches!(self.frames.last(), Some(Frame::Details { summary: None, .. }));
      if let Some(after) = strip_tag(trimmed, "details") {
        let (open, plain, after) = details_open(after);
        if self.frames.len() == 1 {
          self.top_start = Some(written(start));
        }
        self.frames.push(Frame::Details {
          summary: None,
          open,
          blocks: Vec::new(),
          places: Vec::new(),
          start: written(start).min(whole_end),
          more: !plain,
        });
        at = text.len() - after.len();
        tagged = true;
        continue;
      }
      if unnamed && let Some(after) = strip_tag(trimmed, "summary") {
        // Past the tag's own attributes and its `>`. A tag that says anything, or a summary nothing closes, is
        // more than is read of it.
        let (said, after) = match after.find('>') {
          Some(end) => (after[..end].trim(), &after[end + 1..]),
          None => (after, ""),
        };
        let (summary, closed, after) = match after.to_ascii_lowercase().find("</summary>") {
          Some(end) => (&after[..end], true, &after[end + "</summary>".len()..]),
          None => (after, false, ""),
        };
        if let Some(Frame::Details {
          summary: named, more, ..
        }) = self.frames.last_mut()
        {
          *named = Some(markdown_html_text(summary).trim().to_owned());
          *more |= !said.is_empty() || !closed;
        }
        at = text.len() - after.len();
        tagged = true;
        continue;
      }
      if inside && let Some(after) = strip_closing_tag(trimmed, "details") {
        at = text.len() - after.len();
        self.event_end = written(at).min(whole_end);
        self.close_details(true);
        self.event_end = whole_end;
        tagged = true;
        continue;
      }
      if !tagged {
        self.push_block(MarkdownBlock::Html(text[at..].to_owned()));
        break;
      }
      // Up to the next tag of a `<details>` block, past a tag that is none of an open block here.
      let first = trimmed.chars().next().map_or(0, char::len_utf8);
      let end = next_details_tag(&trimmed[first..]).map_or(trimmed.len(), |next| first + next);
      self.read_beside(&trimmed[..end], |within| written(start + within).min(whole_end));
      self.event_end = whole_end;
      at = start + end;
    }
  }

  /// Reads `text`, what stands beside the tags of a `<details>` block in their block of HTML, as Markdown, into
  /// what is open. `written` is where a byte of it is written in the source.
  fn read_beside(&mut self, text: &str, written: impl Fn(usize) -> usize) {
    let mut inner = Self::new();
    inner.finds_definitions = self.finds_definitions;
    let document = inner.read(text, self.options);
    self
      .definitions
      .extend(inner.definitions.drain(..).map(|definition| Definition {
        range: written(definition.range.start)..written(definition.range.end),
        again: definition.again,
      }));
    for (block, place) in document.blocks.into_iter().zip(inner.places) {
      let place = place.written(&written);
      if self.frames.len() == 1 {
        self.top_start = Some(place.range.start);
      }
      self.event_end = place.range.end;
      self.push_placed(block, Some(place.range.start), place);
    }
  }

  /// Ends the frame on top as its closing event would.
  fn end_open_frame(&mut self) {
    match self.frames.last() {
      Some(Frame::Paragraph { .. }) => self.close_paragraph(),
      Some(Frame::Details { .. }) => self.close_details(false),
      _ => {
        self.frames.pop();
      }
    }
  }

  /// Ends the `<details>` block on top. `closed` is whether its closing tag does: one that nothing closes, or
  /// that has no summary, is more than is read of it, and is shown under the word a summary would be.
  fn close_details(&mut self, closed: bool) {
    if let Some(Frame::Details {
      summary,
      open,
      blocks,
      places,
      start,
      more,
    }) = self.frames.pop()
    {
      let more = more || !closed || summary.is_none();
      self.push_placed(
        MarkdownBlock::Details {
          summary: summary.unwrap_or_else(|| "Details".to_owned()),
          open,
          blocks,
        },
        Some(start),
        Place {
          more,
          ..Place::holding(places)
        },
      );
    }
  }

  fn close_list(&mut self) {
    if let Some(Frame::List {
      ordered,
      start,
      items,
      places,
    }) = self.frames.pop()
    {
      // A list ends where its last item does: the range pulldown-cmark gives it runs over the definitions of
      // links written after it, which are no part of it.
      if let Some(last) = places.last() {
        self.event_end = self.event_end.min(last.range.end.max(self.event_start));
      }
      self.push_placed(
        MarkdownBlock::List { ordered, start, items },
        None,
        Place::holding(places),
      );
    }
  }

  fn close_table(&mut self) {
    if let Some(Frame::Table { alignments, rows }) = self.frames.pop() {
      self.push_block(MarkdownBlock::Table { alignments, rows });
    }
  }

  fn close_table_head(&mut self) {
    if let Some(Frame::TableHead { mut cells, mut rows }) = self.frames.pop()
      && let Some(Frame::Table { rows: table_rows, .. }) = self.frames.last_mut()
    {
      if !cells.is_empty() {
        rows.insert(0, MarkdownTableRow::new(true, std::mem::take(&mut cells)));
      }
      table_rows.extend(rows);
    }
  }

  fn close_table_row(&mut self) {
    let Some(Frame::TableRow { cells }) = self.frames.pop() else {
      return;
    };
    match self.frames.last_mut() {
      Some(Frame::TableHead { rows, .. }) => rows.push(MarkdownTableRow::new(true, cells)),
      Some(Frame::Table { rows, .. }) => rows.push(MarkdownTableRow::new(false, cells)),
      _ => {}
    }
  }

  fn close_table_cell(&mut self) {
    if let Some(Frame::TableCell { inlines }) = self.frames.pop()
      && let Some(parent) = self.frames.last_mut()
    {
      match parent {
        Frame::TableRow { cells } | Frame::TableHead { cells, .. } => cells.push(inlines),
        _ => {}
      }
    }
  }

  fn close_item(&mut self) {
    self.end_open_details();
    let range = self.event_start.min(self.event_end)..self.event_end;
    if let Some(Frame::Item { blocks, places }) = self.frames.pop()
      && let Some(Frame::List {
        items,
        places: of_items,
        ..
      }) = self.frames.last_mut()
    {
      items.push(MarkdownListItem::new(blocks));
      of_items.push(Place {
        range,
        ..Place::holding(places)
      });
    }
  }

  fn close_emphasis(&mut self) {
    if let Some(Frame::Emphasis { inlines }) = self.frames.pop() {
      self.push_inline(MarkdownInline::Emphasis(inlines));
    }
  }

  fn close_strong(&mut self) {
    if let Some(Frame::Strong { inlines }) = self.frames.pop() {
      self.push_inline(MarkdownInline::Strong(inlines));
    }
  }

  fn close_strikethrough(&mut self) {
    if let Some(Frame::Strikethrough { inlines }) = self.frames.pop() {
      self.push_inline(MarkdownInline::Strikethrough(inlines));
    }
  }

  fn close_link(&mut self) {
    match self.frames.pop() {
      Some(Frame::Link {
        destination,
        title,
        inlines,
      }) => self.push_inline(MarkdownInline::Link {
        destination,
        title,
        children: inlines,
      }),
      // Without a `|` its words are its target, which the app's title may stand for.
      Some(Frame::WikiLink { target, piped, inlines }) => self.push_inline(MarkdownInline::WikiLink {
        target,
        words: if piped { inlines } else { Vec::new() },
      }),
      _ => {}
    }
  }

  fn close_image(&mut self) {
    if let Some(Frame::Image {
      destination,
      title,
      inlines,
    }) = self.frames.pop()
    {
      self.push_inline(MarkdownInline::Image {
        destination,
        title,
        alt: inlines,
      });
    }
  }

  fn push_text(&mut self, text: &str) {
    match self.frames.last_mut() {
      Some(Frame::HtmlBlock { text: code, pieces }) => {
        pieces.push((code.len(), self.event_start));
        code.push_str(text);
      }
      Some(Frame::CodeBlock { text: code, .. }) | Some(Frame::Kbd { text: code }) | Some(Frame::Tag { text: code }) => {
        code.push_str(text)
      }
      _ => self.push_inline(MarkdownInline::Text(text.to_owned())),
    }
  }

  /// HTML in a block goes into it; in a sentence, `<kbd>` opens a key and
  /// `</kbd>` closes it, and any other tag is kept as it is.
  fn push_html(&mut self, html: &str) {
    if let Some(Frame::HtmlBlock { text, pieces }) = self.frames.last_mut() {
      pieces.push((text.len(), self.event_start));
      text.push_str(html);
      return;
    }
    let tag = html.trim().to_ascii_lowercase();
    if tag == "<kbd>" {
      self.frames.push(Frame::Kbd { text: String::new() });
      return;
    }
    if tag == "</kbd>"
      && let Some(Frame::Kbd { .. }) = self.frames.last()
    {
      if let Some(Frame::Kbd { text }) = self.frames.pop() {
        self.push_inline(MarkdownInline::Kbd(text));
      }
      return;
    }
    if tag == "<tag>" {
      self.frames.push(Frame::Tag { text: String::new() });
      return;
    }
    if tag == "</tag>"
      && let Some(Frame::Tag { .. }) = self.frames.last()
    {
      if let Some(Frame::Tag { text }) = self.frames.pop() {
        self.push_inline(MarkdownInline::Tag(text));
      }
      return;
    }
    self.push_inline(MarkdownInline::Html(html.to_owned()));
  }

  fn push_display_math(&mut self, text: &str) {
    let text = text.trim_matches('\n');
    let Some(Frame::Paragraph { inlines }) = self.frames.last() else {
      self.push_block(MarkdownBlock::Math { text: text.to_owned() });
      return;
    };
    if !inlines.is_empty() {
      self.push_inline(MarkdownInline::Math(text.to_owned()));
      return;
    }

    let empty_paragraph = self.frames.pop();
    self.push_block(MarkdownBlock::Math { text: text.to_owned() });
    if empty_paragraph.is_some() {
      self.frames.push(Frame::Paragraph { inlines: Vec::new() });
    }
  }

  fn push_block(&mut self, block: MarkdownBlock) {
    self.push_placed(block, None, Place::default());
  }

  /// Puts `block` into what is open, with where it is written: `place` says what it holds, and its range is set
  /// here, to the event being read, from `start` where the block starts elsewhere than the event does.
  fn push_placed(&mut self, block: MarkdownBlock, start: Option<usize>, mut place: Place) {
    place.range = match self.frames.last() {
      // A block of the document starts where the first event of it did; a second block of one event starts
      // where the first ended.
      Some(Frame::Document { places, .. }) => {
        let start = self
          .top_start
          .take()
          .unwrap_or_else(|| places.last().map_or(0, |place| place.range.end))
          .min(self.event_end);
        start..self.event_end
      }
      _ => start.unwrap_or(self.event_start).min(self.event_end)..self.event_end,
    };
    match self.frames.last_mut() {
      Some(Frame::Document { blocks, places })
      | Some(Frame::BlockQuote { blocks, places })
      | Some(Frame::Admonition { blocks, places, .. })
      | Some(Frame::Details { blocks, places, .. })
      | Some(Frame::FootnoteDefinition { blocks, places, .. })
      | Some(Frame::Item { blocks, places }) => {
        blocks.push(block);
        places.push(place);
      }
      _ => {}
    }
  }

  fn push_inline(&mut self, inline: MarkdownInline) {
    let range = self.event_start.min(self.event_end)..self.event_end;
    match self.frames.last_mut() {
      Some(Frame::Paragraph { inlines })
      | Some(Frame::Heading { inlines, .. })
      | Some(Frame::TableCell { inlines })
      | Some(Frame::Emphasis { inlines })
      | Some(Frame::Strong { inlines })
      | Some(Frame::Strikethrough { inlines })
      | Some(Frame::Link { inlines, .. })
      | Some(Frame::WikiLink { inlines, .. })
      | Some(Frame::Image { inlines, .. }) => inlines.push(inline),
      Some(Frame::Item { blocks, places })
      | Some(Frame::BlockQuote { blocks, places })
      | Some(Frame::Admonition { blocks, places, .. })
      | Some(Frame::Details { blocks, places, .. })
      | Some(Frame::FootnoteDefinition { blocks, places, .. }) => {
        push_implicit_paragraph_inline(blocks, places, inline, range)
      }
      // A key in a key, or anything in a tag: its words go into the key's or the tag's.
      Some(Frame::Kbd { text }) | Some(Frame::Tag { text }) => {
        if let MarkdownInline::Text(words) = inline {
          text.push_str(&words);
        }
      }
      _ => {}
    }
  }
}

/// Puts `inline`, read at `range` of the source with no paragraph round it (the text of an item of a tight
/// list), into the paragraph `blocks` end with, or into a new one.
fn push_implicit_paragraph_inline(
  blocks: &mut Vec<MarkdownBlock>,
  places: &mut Vec<Place>,
  inline: MarkdownInline,
  range: std::ops::Range<usize>,
) {
  if let Some(MarkdownBlock::Paragraph(inlines)) = blocks.last_mut() {
    inlines.push(inline);
    if let Some(place) = places.last_mut() {
      place.range.end = place.range.end.max(range.end);
    }
  } else {
    blocks.push(MarkdownBlock::Paragraph(vec![inline]));
    places.push(Place {
      range,
      ..Place::default()
    });
  }
}

/// What follows `<tag` (or `<tag>`) at the start of `text`, where the tag is that one.
fn strip_tag<'t>(text: &'t str, tag: &str) -> Option<&'t str> {
  let rest = text.strip_prefix('<')?;
  let name = rest.get(..tag.len())?;
  if !name.eq_ignore_ascii_case(tag) {
    return None;
  }
  let after = &rest[tag.len()..];
  after
    .starts_with(|c: char| c == '>' || c.is_whitespace())
    .then_some(after)
}

/// What follows `</tag>` at the start of `text`, where the closing tag is that one.
fn strip_closing_tag<'t>(text: &'t str, tag: &str) -> Option<&'t str> {
  let rest = text.strip_prefix("</")?;
  let name = rest.get(..tag.len())?;
  if !name.eq_ignore_ascii_case(tag) {
    return None;
  }
  rest[tag.len()..].trim_start().strip_prefix('>')
}

/// Where the next tag that opens or closes a `<details>` block starts in `text`.
fn next_details_tag(text: &str) -> Option<usize> {
  text.match_indices('<').map(|(at, _)| at).find(|at| {
    let here = &text[*at..];
    strip_tag(here, "details").is_some() || strip_closing_tag(here, "details").is_some()
  })
}

/// Whether a `<details` tag says `open`, whether it says nothing more than that (`<details>`, `<details open>`),
/// and what follows the tag.
fn details_open(after_name: &str) -> (bool, bool, &str) {
  match after_name.find('>') {
    Some(end) => {
      let attributes = after_name[..end].trim();
      let open = attributes
        .split_whitespace()
        .any(|attribute| attribute.eq_ignore_ascii_case("open") || attribute.to_ascii_lowercase().starts_with("open="));
      let plain = attributes.is_empty() || attributes.eq_ignore_ascii_case("open");
      (open, plain, &after_name[end + 1..])
    }
    None => (false, false, ""),
  }
}

fn admonition_kind(kind: BlockQuoteKind) -> MarkdownAdmonitionKind {
  match kind {
    BlockQuoteKind::Note => MarkdownAdmonitionKind::Note,
    BlockQuoteKind::Tip => MarkdownAdmonitionKind::Tip,
    BlockQuoteKind::Important => MarkdownAdmonitionKind::Important,
    BlockQuoteKind::Warning => MarkdownAdmonitionKind::Warning,
    BlockQuoteKind::Caution => MarkdownAdmonitionKind::Caution,
  }
}

fn heading_level(level: HeadingLevel) -> MarkdownHeadingLevel {
  match level {
    HeadingLevel::H1 => MarkdownHeadingLevel::H1,
    HeadingLevel::H2 => MarkdownHeadingLevel::H2,
    HeadingLevel::H3 => MarkdownHeadingLevel::H3,
    HeadingLevel::H4 => MarkdownHeadingLevel::H4,
    HeadingLevel::H5 => MarkdownHeadingLevel::H5,
    HeadingLevel::H6 => MarkdownHeadingLevel::H6,
  }
}

fn code_block_kind(kind: CodeBlockKind<'_>) -> MarkdownCodeBlockKind {
  match kind {
    CodeBlockKind::Indented => MarkdownCodeBlockKind::Indented,
    CodeBlockKind::Fenced(said) => {
      let said = said.trim();
      let (language, info) = said.split_once(char::is_whitespace).unwrap_or((said, ""));
      MarkdownCodeBlockKind::Fenced {
        language: Some(language)
          .filter(|language| !language.is_empty())
          .map(str::to_owned),
        info: Some(info.trim()).filter(|info| !info.is_empty()).map(str::to_owned),
      }
    }
  }
}

fn table_alignment(alignment: CmarkAlignment) -> MarkdownTableAlignment {
  match alignment {
    CmarkAlignment::None => MarkdownTableAlignment::None,
    CmarkAlignment::Left => MarkdownTableAlignment::Left,
    CmarkAlignment::Center => MarkdownTableAlignment::Center,
    CmarkAlignment::Right => MarkdownTableAlignment::Right,
  }
}

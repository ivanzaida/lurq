//! The links of a document as it shows them: each in the look the app gives it, with what the app puts after its
//! words (a host, an address), and laid out so that nothing the document's text holds can draw those runs away
//! from the words.
//!
//! A document is one text for the engine that lays it out ([`super::document`]). What it shows of a link beyond
//! the link's words is put into that text here, as bytes the text does not say: they are laid out and drawn, and
//! are in no copy of the document, under no selection of it and in nothing that reads it
//! ([`TextInput::generated`](crate::components::TextInput::generated)).
//!
//! Bidi reorders each laid-out line on its own. A link that wraps leaves its first part at the end of one line
//! and the rest at the start of the next, so where its words land beside the text round them depends on the
//! direction of the paragraph they are in, which bidi takes from the paragraph's first letter (rule P2), a link's
//! own words never counting. A line break starts a new such paragraph.
//!
//! - In a left-to-right paragraph the link is `LRM LRI words runs PDI LRM`. The marks make the link left to right among
//!   left-to-right neighbours, so the end of a line is its right end: a part of the words that ends a line has nothing
//!   after it, and the part that starts the next line is followed by the runs.
//! - In a right-to-left paragraph the end of a line is its left end, so a part of the words that ends a line would have
//!   the text before the link on its right. There the link is `RLM RLI LRI runs PDI FSI words PDI PDI RLM`: a
//!   right-to-left isolate that holds the runs first and the words second draws the words left of the runs. When the
//!   link wraps, the line it starts on has the runs with the words' first part on their left, and the line it ends on
//!   starts, at its right end, with the rest.
//!
//! Either way the runs follow the words, left to right, and no line puts another link's host or other text right
//! after a link's words. Where a link has runs, word joiners at the line break opportunities inside it keep it on
//! one line where the text's layout allows; the marks keep a break that still happens safe. A link with no runs
//! is its words alone: they break at the end of a row where any words do, as the same words break in an editor
//! that is typed in, so that a document reads on the rows it is edited on. The isolates nest at most three
//! deep: a sentence with a link has no directional control of its own
//! ([`RichText::shown`](crate::components::RichText)), since Unicode bidi nests at most 125 levels deep and past
//! that ignores an isolate, so 63 overrides before a link would reverse the host after it again.
//!
//! A link whose words draw nothing (none, or only spaces, invisible characters and combining marks with no
//! letter) is its words as text, in an isolate of their own: no runs, nothing to press. It still has its place
//! among the document's links.

use std::{ops::Range, sync::Arc};

use super::{MarkdownLink, MarkdownLinkPresentation};
use crate::{
  app::theme::{MarkdownInlineStyle, MarkdownLinkState, ThemeMarkdown},
  components::{
    ParagraphKind, RichText, StyledSpan,
    styled_text::{
      DETAILS_LINK, FOOTNOTE_LINK, ReadLink, ShownLink, link_ranges, paragraph_of, paragraph_ranges, slice_objects,
      text_with_labels,
    },
  },
  markdown::{
    Direction, FIRST_STRONG_ISOLATE, LEFT_TO_RIGHT_ISOLATE, LEFT_TO_RIGHT_MARK, POP_DIRECTIONAL_ISOLATE,
    RIGHT_TO_LEFT_ISOLATE, RIGHT_TO_LEFT_MARK, WORD_JOINER, has_right_to_left, is_invisible, line_break_offsets,
    paragraph_breaks_as_spaces, strip_bidi_controls,
  },
};

/// A document with its links as it shows them.
pub(super) struct Presented {
  /// The document, with what it shows beyond what it says in its text.
  pub(super) rich: RichText,
  /// The bytes of its text that it does not say, in the order of the text.
  pub(super) generated: Vec<Range<usize>>,
  /// Its links that are drawn as links or have runs after them, in the order of the text: one for each link the
  /// spans of the text hold.
  pub(super) links: Vec<ShownLink>,
  /// Where bytes were put into the text it was read as, and how many were put there and before.
  put: Vec<(usize, usize)>,
}

impl Presented {
  /// Where the byte `at` of the text the document was read as is in the text it shows: after what was put
  /// there, as the start of a range is, or before it, as its end is.
  pub(super) fn byte(&self, at: usize, start: bool) -> usize {
    let before = self
      .put
      .partition_point(|(put, _)| if start { *put <= at } else { *put < at });
    at + before.checked_sub(1).map_or(0, |last| self.put[last].1)
  }

  /// The bytes `range` of the text the document was read as, in the text it shows.
  pub(super) fn range(&self, range: Range<usize>) -> Range<usize> {
    let start = self.byte(range.start, true);
    start..self.byte(range.end, false).max(start)
  }
}

/// The way back from a footnote a document shows at its end to where the text first refers to it: an arrow
/// after the footnote's first paragraph, a link of the document's own.
pub(super) struct Back<'a> {
  /// The number of each footnote the text refers to, by its label.
  pub(super) numbers: &'a std::collections::HashMap<String, usize>,
  /// The arrow, and its type over the footnote's.
  pub(super) glyph: char,
  pub(super) style: MarkdownInlineStyle,
}

/// What one link puts into the text: before its words, at bytes inside them, and after them.
#[derive(Default)]
struct Block {
  before: String,
  /// The bytes of the words a joiner stands before: none where the link has no runs.
  joins: Vec<usize>,
  after: String,
  /// The bytes of each run in `before` (true) or in `after`, with the run's place among the link's.
  runs: Vec<(bool, Range<usize>, usize)>,
  /// Where what the pointer takes starts in `before`, and where it ends in `after`.
  reach: (usize, usize),
}

/// What a piece of a link's block is.
#[derive(Clone, Copy, PartialEq)]
enum Role {
  Mark,
  Words,
  Run(usize),
}

impl Block {
  /// The block of a link of a paragraph that runs `direction`: its `words` and its `runs`, both without
  /// directional controls and breaks.
  fn new(direction: Direction, words: &str, runs: &[String]) -> Self {
    let mut pieces: Vec<(Role, String)> = Vec::new();
    let mark = |pieces: &mut Vec<(Role, String)>, mark: char| pieces.push((Role::Mark, mark.to_string()));
    // A piece in an isolate of its own where it holds what would reorder in a left-to-right one.
    let isolated = |pieces: &mut Vec<(Role, String)>, role: Role, text: &str| {
      if text.is_empty() {
        return;
      }
      if has_right_to_left(text) {
        pieces.push((Role::Mark, FIRST_STRONG_ISOLATE.to_string()));
        pieces.push((role, text.to_owned()));
        pieces.push((Role::Mark, POP_DIRECTIONAL_ISOLATE.to_string()));
      } else {
        pieces.push((role, text.to_owned()));
      }
    };
    let inside;
    match direction {
      Direction::LeftToRight => {
        mark(&mut pieces, LEFT_TO_RIGHT_MARK);
        mark(&mut pieces, LEFT_TO_RIGHT_ISOLATE);
        let start = pieces.len();
        isolated(&mut pieces, Role::Words, words);
        for (index, run) in runs.iter().enumerate() {
          isolated(&mut pieces, Role::Run(index), run);
        }
        inside = start..pieces.len();
        mark(&mut pieces, POP_DIRECTIONAL_ISOLATE);
        mark(&mut pieces, LEFT_TO_RIGHT_MARK);
      }
      Direction::RightToLeft => {
        mark(&mut pieces, RIGHT_TO_LEFT_MARK);
        mark(&mut pieces, RIGHT_TO_LEFT_ISOLATE);
        let start = pieces.len();
        mark(&mut pieces, LEFT_TO_RIGHT_ISOLATE);
        for (index, run) in runs.iter().enumerate() {
          isolated(&mut pieces, Role::Run(index), run);
        }
        mark(&mut pieces, POP_DIRECTIONAL_ISOLATE);
        mark(&mut pieces, FIRST_STRONG_ISOLATE);
        pieces.push((Role::Words, words.to_owned()));
        mark(&mut pieces, POP_DIRECTIONAL_ISOLATE);
        inside = start..pieces.len();
        mark(&mut pieces, POP_DIRECTIONAL_ISOLATE);
        mark(&mut pieces, RIGHT_TO_LEFT_MARK);
      }
    }
    // A word joiner at each line break opportunity inside the link, so a line breaks before it or after it.
    let text: String = pieces[inside.clone()].iter().map(|(_, text)| text.as_str()).collect();
    let mut breaks = line_break_offsets(&text).peekable();
    let mut joined: Vec<(Role, String, bool)> = Vec::with_capacity(pieces.len());
    let mut offset = 0;
    for (index, (role, piece)) in pieces.into_iter().enumerate() {
      let within = inside.contains(&index);
      if !within {
        joined.push((role, piece, false));
        continue;
      }
      let end = offset + piece.len();
      let mut from = 0;
      while let Some(at) = breaks.next_if(|at| *at <= end) {
        let split = at - offset;
        if split > from {
          joined.push((role, piece[from..split].to_owned(), true));
        }
        joined.push((Role::Mark, WORD_JOINER.to_string(), true));
        from = split;
      }
      if from < piece.len() {
        joined.push((role, piece[from..].to_owned(), true));
      }
      offset = end;
    }
    // What stands before the first of the words goes before them, what stands after the last after them, and a
    // joiner between two parts of them at the byte it stands before. A link with no runs has no joiner in its
    // words: a row ends inside it where it would end inside the same words of an editor.
    let first = joined.iter().position(|(role, ..)| *role == Role::Words);
    let last = joined.iter().rposition(|(role, ..)| *role == Role::Words);
    let mut block = Self::default();
    let mut said = 0;
    let (mut reach_from, mut reach_to) = (None, 0);
    for (index, (role, piece, within)) in joined.into_iter().enumerate() {
      let before = first.is_none_or(|first| index < first);
      let after = last.is_some_and(|last| index > last);
      if role == Role::Words {
        said += piece.len();
        continue;
      }
      if !before && !after {
        if !runs.is_empty() {
          block.joins.push(said);
        }
        continue;
      }
      let out = if before { &mut block.before } else { &mut block.after };
      if within && before && reach_from.is_none() {
        reach_from = Some(out.len());
      }
      let start = out.len();
      out.push_str(&piece);
      if let Role::Run(run) = role {
        block.runs.push((before, start..out.len(), run));
      }
      if within && after {
        reach_to = out.len();
      }
    }
    block.reach = (reach_from.unwrap_or(block.before.len()), reach_to);
    block
  }
}

/// `rich`, a document read to be shown with its links `read`, as it shows them: each link in the look `presenter`
/// gives it, or the theme's without one, a reference to a footnote in `look`'s own. With `back`, each footnote
/// the text refers to has the way back after it.
pub(super) fn present(
  rich: RichText,
  read: &[ReadLink],
  presenter: Option<&super::MarkdownLinkPresenter>,
  look: &ThemeMarkdown,
  back: Option<&Back<'_>>,
) -> Presented {
  let RichText {
    text,
    mut spans,
    paragraphs,
    mut objects,
  } = rich;
  // The references to footnotes and the summaries of `<details>` blocks, which are links of the document's own,
  // among its links by where they stand.
  let references: Vec<Range<usize>> = link_ranges(&spans)
    .into_iter()
    .filter(|(_, target, _)| target.starts_with(FOOTNOTE_LINK) || target.starts_with(DETAILS_LINK))
    .map(|(range, ..)| range)
    .collect();
  // Where a box ends and the next one starts with nothing between them (two keys): a joiner keeps them two
  // boxes that meet, where runs of one look that touch would be one.
  let seams: Vec<usize> = spans
    .windows(2)
    .filter(|pair| pair[0].style.code && pair[1].style.code && pair[0].range.end == pair[1].range.start)
    .map(|pair| pair[0].range.end)
    .collect();
  let footnoted = back.is_some()
    && paragraphs
      .iter()
      .any(|kind| matches!(kind, ParagraphKind::Footnote { .. }));
  if read.is_empty() && references.is_empty() && seams.is_empty() && !footnoted {
    return Presented {
      rich: RichText {
        text,
        spans,
        paragraphs,
        objects,
      },
      generated: Vec::new(),
      links: Vec::new(),
      put: Vec::new(),
    };
  }
  let ranges = paragraph_ranges(&text);
  // The direction of the bidi paragraph a byte is in: that of its first letter outside the words of its links.
  let mut known: Option<(usize, Direction)> = None;
  let mut direction = |at: usize| {
    let index = paragraph_of(&ranges, at);
    if let Some((_, direction)) = known.filter(|(held, _)| *held == index) {
      return direction;
    }
    let paragraph = &ranges[index];
    let mut links = read[read.partition_point(|link| link.words.end <= paragraph.start)..]
      .iter()
      .peekable();
    let mut found = Direction::LeftToRight;
    for (offset, ch) in text[paragraph.clone()].char_indices() {
      let byte = paragraph.start + offset;
      while links.next_if(|link| link.words.end <= byte).is_some() {}
      if links.peek().is_some_and(|link| link.words.contains(&byte)) {
        continue;
      }
      if let Some(direction) = Direction::of_letter(ch) {
        found = direction;
        break;
      }
    }
    known = Some((index, found));
    found
  };
  // What is put into the text, in its order: where, and what.
  let mut puts: Vec<(usize, String)> = Vec::new();
  // The links that are shown, each with what its block holds, to be placed once the text is whole.
  struct Placed {
    link: MarkdownLink,
    presentation: MarkdownLinkPresentation,
    words: Range<usize>,
    /// The places of its block's parts among `puts`: what stands before its words, and after them.
    block: Option<(usize, usize, Block)>,
  }
  let mut placed: Vec<Placed> = Vec::new();
  // The words of the links that are text: they are no link of the text.
  let mut unlinked: Vec<Range<usize>> = Vec::new();
  let mut references = references.into_iter().peekable();
  let mut refer = |until: usize, placed: &mut Vec<Placed>| {
    while let Some(words) = references.next_if(|range| range.start < until) {
      let target = spans
        .iter()
        .find(|span| span.range.start == words.start)
        .and_then(|span| span.style.link.clone())
        .unwrap_or_else(|| Arc::from(FOOTNOTE_LINK));
      // A summary is drawn as its paragraph is, under the pointer and with the focus too; a reference in the
      // look of the theme's for one.
      let presentation = if target.starts_with(DETAILS_LINK) {
        MarkdownLinkPresentation::link()
          .style(MarkdownInlineStyle::default())
          .hovered(MarkdownLinkState::new())
          .focused(MarkdownLinkState::new())
      } else {
        MarkdownLinkPresentation::link().style(look.footnote_reference.clone())
      };
      placed.push(Placed {
        link: MarkdownLink::new(target, "", &text[words.clone()], placed.len()),
        presentation,
        words,
        block: None,
      });
    }
  };
  for link in read {
    let index = link.index;
    refer(link.words.start, &mut placed);
    let words = text_with_labels(&text[link.words.clone()], &slice_objects(&objects, link.words.clone()));
    let told = MarkdownLink::new(link.destination.clone(), &link.title, &words, index);
    if is_invisible(&words) {
      // Words that draw nothing would leave the runs where nothing marks them as this link's: right after
      // another link's words. Such a link is its words, as text in an isolate of their own, and nothing to press.
      puts.push((link.words.start, FIRST_STRONG_ISOLATE.to_string()));
      puts.push((link.words.end, POP_DIRECTIONAL_ISOLATE.to_string()));
      if !link.words.is_empty() {
        unlinked.push(link.words.clone());
      }
      continue;
    }
    let mut presentation = presenter.map_or_else(MarkdownLinkPresentation::link, |present| present(&told));
    let runs: Vec<String> = presentation
      .trailing
      .iter()
      .map(|run| paragraph_breaks_as_spaces(&strip_bidi_controls(&run.text)).into_owned())
      .collect();
    // A link the app gives no style of its own is in the theme's mark of a link, as an editor's is.
    if presentation.as_text {
      presentation.style = None;
    }
    let block = Block::new(direction(link.words.start), &text[link.words.clone()], &runs);
    let before = puts.len();
    puts.push((link.words.start, block.before.clone()));
    puts.extend(
      block
        .joins
        .iter()
        .map(|at| (link.words.start + at, WORD_JOINER.to_string())),
    );
    let after = puts.len();
    puts.push((link.words.end, block.after.clone()));
    placed.push(Placed {
      link: told,
      presentation,
      words: link.words.clone(),
      block: Some((before, after, block)),
    });
  }
  refer(usize::MAX, &mut placed);
  // The way back from each footnote the text refers to: a space and the arrow after its first paragraph. With
  // each, its place among `puts`, the footnote's label and its number.
  let mut backs: Vec<(usize, String, usize)> = Vec::new();
  if let Some(back) = back {
    for (index, kind) in paragraphs.iter().enumerate() {
      let ParagraphKind::Footnote { label: mark } = kind else {
        continue;
      };
      let Some(number) = mark.strip_suffix('.').and_then(|number| number.parse::<usize>().ok()) else {
        continue;
      };
      let Some((label, _)) = back.numbers.iter().find(|(_, held)| **held == number) else {
        continue;
      };
      backs.push((puts.len(), label.clone(), number));
      puts.push((ranges[index].end, format!(" {}", back.glyph)));
    }
  }
  // The text with what is put into it, and where each thing put stands in it.
  let mut shown = String::with_capacity(text.len() + puts.iter().map(|(_, put)| put.len()).sum::<usize>());
  let mut stands = vec![0; puts.len()];
  let mut put = Vec::with_capacity(puts.len() + seams.len());
  let mut generated: Vec<Range<usize>> = Vec::new();
  let (mut from, mut added) = (0, 0);
  // What the links put and the joiners between boxes, in the order of the text: those of a link in their own
  // order where they stand at one byte.
  let joiner = WORD_JOINER.to_string();
  let mut order: Vec<(usize, Option<usize>)> = puts
    .iter()
    .enumerate()
    .map(|(index, (at, _))| (*at, Some(index)))
    .chain(seams.iter().map(|at| (*at, None)))
    .collect();
  order.sort_by_key(|(at, _)| *at);
  for (at, index) in &order {
    let piece = index.map_or(&joiner, |index| &puts[index].1);
    shown.push_str(&text[from..*at]);
    from = *at;
    if let Some(index) = index {
      stands[*index] = shown.len();
    }
    if !piece.is_empty() {
      match generated.last_mut() {
        Some(last) if last.end == shown.len() => last.end += piece.len(),
        _ => generated.push(shown.len()..shown.len() + piece.len()),
      }
    }
    shown.push_str(piece);
    added += piece.len();
    put.push((*at, added));
  }
  shown.push_str(&text[from..]);
  let mut presented = Presented {
    rich: RichText::plain(""),
    generated,
    links: Vec::new(),
    put,
  };
  // A link shown as its words is no link of the text.
  let mut unlinked = unlinked.into_iter().peekable();
  spans.retain_mut(|span| {
    while unlinked.next_if(|words| words.end <= span.range.start).is_some() {}
    if unlinked.peek().is_some_and(|words| words.start <= span.range.start) {
      (span.style.link, span.style.link_title, span.style.wiki) = (None, None, None);
    }
    !span.style.is_plain()
  });
  for span in &mut spans {
    *span = StyledSpan::new(presented.range(span.range.clone()), span.style.clone());
  }
  for object in &mut objects {
    object.at = presented.byte(object.at, true);
  }
  presented.links = placed
    .into_iter()
    .map(|link| {
      let label = presented.range(link.words);
      let (mut trailing, mut reach, mut runs) = (0..0, label.clone(), Vec::new());
      if let Some((before, after, block)) = link.block {
        let styles: Vec<&MarkdownInlineStyle> = link.presentation.trailing.iter().map(|run| &run.style).collect();
        // The bytes of each run: its parts, with the joiners between them.
        let mut held: Vec<Option<Range<usize>>> = vec![None; styles.len()];
        for (in_before, range, run) in &block.runs {
          let base = stands[if *in_before { before } else { after }];
          let range = base + range.start..base + range.end;
          let slot = &mut held[*run];
          *slot = Some(
            slot
              .as_ref()
              .map_or(range.clone(), |all| all.start.min(range.start)..all.end.max(range.end)),
          );
        }
        runs = held
          .into_iter()
          .zip(styles)
          .filter_map(|(range, style)| Some((range?, style.clone())))
          .collect();
        if let (Some(first), Some(last)) = (
          runs.iter().map(|(range, _): &(Range<usize>, _)| range.start).min(),
          runs.iter().map(|(range, _): &(Range<usize>, _)| range.end).max(),
        ) {
          trailing = first..last;
        }
        reach = stands[before] + block.reach.0..stands[after] + block.reach.1;
      }
      ShownLink {
        link: link.link,
        presentation: link.presentation,
        label,
        trailing,
        target: reach,
        runs,
      }
    })
    .collect();
  // The way back is a link over the arrow, which the text does not say: named for what reads the tree.
  if let Some(back) = back.filter(|_| !backs.is_empty()) {
    let locale = crate::ui::current_locale();
    for (put, label, number) in backs {
      let start = stands[put] + ' '.len_utf8();
      let range = start..start + back.glyph.len_utf8();
      let target: Arc<str> = format!("{}{label}", super::document::REFERENCE_LINK).into();
      let name = crate::core::fill(&locale.editing.back_to_reference, &[("number", &number.to_string())]);
      spans.push(StyledSpan::new(
        range.clone(),
        crate::components::SpanStyle::default().link(target.clone()),
      ));
      presented.links.push(ShownLink {
        link: MarkdownLink::new(target, "", &name, 0),
        presentation: MarkdownLinkPresentation::link()
          .style(back.style.clone())
          .hovered(MarkdownLinkState::new())
          .focused(MarkdownLinkState::new()),
        label: range.clone(),
        trailing: 0..0,
        target: range,
        runs: Vec::new(),
      });
    }
    spans.sort_by_key(|span| span.range.start);
    presented.links.sort_by_key(|link| link.label.start);
  }
  presented.rich = RichText {
    text: shown,
    spans,
    paragraphs,
    objects,
  };
  presented
}

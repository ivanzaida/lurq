use std::{
  collections::{BTreeMap, BTreeSet},
  ops::Range,
};

use cosmic_text::{Align, Hinting, ShapeLine, ShapeWord, Wrap};

use super::super::InputConfig;

pub(super) struct Cluster {
  pub(super) range: Range<usize>,
  pub(super) locations: Vec<(usize, usize, usize)>,
  pub(super) advance_bound: f32,
  pub(super) token: Option<usize>,
  pub(super) rank: usize,
  pub(super) word_end: bool,
}

pub(super) struct Paragraph {
  pub(super) shape: ShapeLine,
  pub(super) styles: Vec<usize>,
  pub(super) metrics: Vec<(f32, f32)>,
  pub(super) blank_words: Vec<Option<usize>>,
  pub(super) clusters: Vec<Cluster>,
}

impl Paragraph {
  /// The paragraph's glyph styles and metrics; `with_clusters`, also the
  /// clusters that padded rows are broken and filled by. Rows without
  /// padding are laid out by cosmic-text and need none.
  ///
  /// A range that is a box ([`InputConfig::object_size`]) has the glyphs of
  /// its character made as wide as the box, with the ascent and the descent
  /// `object_band` gives, the input's own: the rows are then broken and laid
  /// out with the box in them, whatever font the character fell to.
  pub(super) fn new(
    original: &ShapeLine,
    config: &InputConfig,
    with_clusters: bool,
    object_band: Option<(f32, f32)>,
  ) -> Self {
    let mut shape = original.clone();
    // A glyph of a run that goes right to left says so in its metadata, for the cache of shaped words alone.
    for glyph in shape
      .spans
      .iter_mut()
      .filter(|span| span.level.is_rtl())
      .flat_map(|span| &mut span.words)
      .flat_map(|word| &mut word.glyphs)
    {
      glyph.metadata = crate::app::glyph_engine::direction::span_of(glyph.metadata);
    }
    join_whole(&mut shape, config);
    let mut styles = Vec::new();
    let mut metrics = Vec::new();
    let mut blank_words = Vec::new();
    let mut word_id = 0;
    let mut ends = BTreeSet::new();
    let mut clusters: BTreeMap<(usize, usize), Cluster> = BTreeMap::new();
    // The clusters of boxes that have their width already: a cluster of several glyphs has it on its first.
    let mut boxed = BTreeSet::new();
    for (span_index, span) in shape.spans.iter_mut().enumerate() {
      for (word_index, word) in span.words.iter_mut().enumerate() {
        word_id += 1;
        if let Some(end) = word.glyphs.iter().map(|glyph| glyph.end).max() {
          ends.insert(end);
        }
        for (glyph_index, glyph) in word.glyphs.iter_mut().enumerate() {
          let style = glyph.metadata;
          glyph.metadata = styles.len();
          styles.push(style);
          blank_words.push(word.blank.then_some(word_id));
          let em = glyph
            .metrics_opt
            .map_or(config.base.font_size, |metrics| metrics.font_size);
          if let Some((width, _)) = style.checked_sub(1).and_then(|token| config.object_size(token)) {
            let first = boxed.insert((glyph.start, glyph.end));
            glyph.x_advance = if first { width / em.max(1.0) } else { 0.0 };
            (glyph.x_offset, glyph.y_offset) = (0.0, 0.0);
            if let Some((ascent, descent)) = object_band {
              (glyph.ascent, glyph.descent) = (ascent / em.max(1.0), descent / em.max(1.0));
            }
          }
          metrics.push((glyph.ascent * em, glyph.descent * em));
          if !with_clusters {
            continue;
          }
          let token = style.checked_sub(1);
          let entry = clusters.entry((glyph.start, glyph.end)).or_insert_with(|| Cluster {
            range: glyph.start..glyph.end,
            locations: Vec::new(),
            advance_bound: 0.0,
            token,
            rank: 0,
            word_end: false,
          });
          entry.locations.push((span_index, word_index, glyph_index));
          entry.advance_bound += glyph.width(config.base.font_size).abs();
        }
      }
    }
    if !with_clusters {
      return Self {
        shape,
        styles,
        metrics,
        blank_words,
        clusters: Vec::new(),
      };
    }
    let visual = shape.layout(
      config.base.font_size,
      None,
      Wrap::None,
      Some(Align::Left),
      None,
      Hinting::Disabled,
    );
    let glyphs: Vec<_> = visual.into_iter().flat_map(|row| row.glyphs).collect();
    let mut order: Vec<_> = super::visual_bounds(&glyphs).into_iter().collect();
    order.sort_by(|a, b| a.1.0.total_cmp(&b.1.0).then(a.0.cmp(&b.0)));
    for (rank, (range, _)) in order.into_iter().enumerate() {
      if let Some(cluster) = clusters.get_mut(&range) {
        cluster.rank = rank;
      }
    }
    let mut clusters: Vec<_> = clusters.into_values().collect();
    for cluster in &mut clusters {
      cluster.word_end = ends.contains(&cluster.range.end);
    }
    Self {
      shape,
      styles,
      metrics,
      blank_words,
      clusters,
    }
  }
}

/// Makes one word of the words of each run that a row is not to end in ([`TokenChip::whole`](super::super::TokenChip)):
/// two words that meet inside such a run are one, the space between them a part of it, as a word joiner between
/// them would make them. Rows are broken between words, so the run goes to the next row whole where it does not
/// fit on its own, and is broken by its glyphs only where it is wider than a row.
///
/// In text that runs left to right the run is a word of its glyphs alone, in a span of its own, as a document's
/// link is in the isolate its marks make: what is written against it with no space (a comma after it, a bracket
/// before it) is a word of the span beside it, and cosmic-text breaks a word that is wider than a row from where
/// the row stands when the word starts its span. So the rows end at the same glyphs typed in as read, in a link
/// wider than a row and at a comma after a link too.
fn join_whole(shape: &mut ShapeLine, config: &InputConfig) {
  if !config.styles.iter().any(|style| style.chip.whole.is_some()) {
    return;
  }
  // A glyph's metadata is its style's place and one, here: none for the input's own type.
  let whole = |metadata: usize| {
    metadata
      .checked_sub(1)
      .and_then(|token| config.styles.get(token))
      .and_then(|style| style.chip.whole)
  };
  let rtl = shape.rtl;
  let mut spans = Vec::with_capacity(shape.spans.len());
  for mut span in std::mem::take(&mut shape.spans) {
    if rtl || span.level.is_rtl() {
      join_words(&mut span.words, &whole);
      spans.push(span);
      continue;
    }
    // The words, cut where a run starts and ends in one, and those of one run made one: each with its run.
    let mut words: Vec<(ShapeWord, Option<u32>)> = Vec::with_capacity(span.words.len());
    for word in std::mem::take(&mut span.words) {
      let blank = word.blank;
      if word.glyphs.is_empty() {
        words.push((word, None));
        continue;
      }
      // Whether the glyph before this one was of this word: a piece of no run is of one word alone.
      let mut same_word = false;
      for glyph in word.glyphs {
        let run = whole(glyph.metadata);
        match words.last_mut() {
          Some((last, of)) if *of == run && (run.is_some() || same_word) => {
            // A run of several words is none of them blank: its spaces are a part of it.
            last.blank &= blank && same_word;
            last.glyphs.push(glyph);
          }
          _ => words.push((
            ShapeWord {
              blank,
              glyphs: vec![glyph],
            },
            run,
          )),
        }
        same_word = true;
      }
    }
    if !words.iter().any(|(_, run)| run.is_some()) {
      span.words = words.into_iter().map(|(word, _)| word).collect();
      spans.push(span);
      continue;
    }
    // A span ends before each run, and after it.
    let mut part = super::empty_span(&span);
    let mut after_run = false;
    for (word, run) in words {
      if (run.is_some() || after_run) && !part.words.is_empty() {
        spans.push(std::mem::replace(&mut part, super::empty_span(&span)));
      }
      part.words.push(word);
      after_run = run.is_some();
    }
    spans.push(part);
  }
  shape.spans = spans;
}

/// Makes one word of the words of `words` that meet in a run, in the order they are kept in.
fn join_words(words: &mut Vec<ShapeWord>, whole: &impl Fn(usize) -> Option<u32>) {
  let meet = |left: &ShapeWord, right: &ShapeWord| {
    left.glyphs.iter().any(|a| {
      let run = whole(a.metadata);
      run.is_some()
        && right
          .glyphs
          .iter()
          .any(|b| (a.end == b.start || b.end == a.start) && whole(b.metadata) == run)
    })
  };
  let mut joined: Vec<ShapeWord> = Vec::with_capacity(words.len());
  for word in std::mem::take(words) {
    match joined.last_mut() {
      Some(last) if meet(last, &word) => {
        last.blank = false;
        last.glyphs.extend(word.glyphs);
      }
      _ => joined.push(word),
    }
  }
  *words = joined;
}

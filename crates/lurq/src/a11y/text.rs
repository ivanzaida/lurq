//! A text input's text as assistive tools read it: its lines as runs of characters, each where it is drawn, and
//! where its caret and selection are among them. What UI Automation's text pattern and NSAccessibility's text are
//! made of: a screen reader reads by character, word and line, a magnifier follows the caret.

use crate::node::{node_kind::TextInputState, transform::Transform2D};

/// The most characters a run holds: AccessKit counts a run's characters and words in a byte. A longer line goes on
/// in the next run.
const RUN_CHARACTERS: usize = 255;

/// A piece of a line of a text input's text: a whole line, or a part of one longer than a run holds.
#[derive(Clone, Debug, PartialEq)]
pub struct A11yTextRun {
  /// What it says, with the line's break at its end where the line ends in one.
  pub text: String,
  /// Where it starts in the text the input shows (its mask's characters for a password), in bytes.
  pub start: usize,
  /// How long each character is, in bytes: what is selected as one (a letter with its marks, an emoji).
  pub character_lengths: Vec<u8>,
  /// Where each character starts and how wide it is, from the edge the run starts at (its left, its right for one
  /// that runs right to left), in logical pixels.
  pub positions: Vec<f32>,
  pub widths: Vec<f32>,
  /// The characters a word starts at: after a space, as the editor's Ctrl+arrows go.
  pub word_starts: Vec<u8>,
  /// Where it is drawn, in logical pixels of the window: `[x, y, width, height]`.
  pub bounds: [f32; 4],
  /// Its characters run right to left, as Arabic and Hebrew do.
  pub right_to_left: bool,
  /// It goes on from the run before it, on the same line.
  pub continues: bool,
}

/// A place in the text: a run, and a character in it (its length for the place after its last).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct A11yTextPosition {
  pub run: usize,
  pub character: usize,
}

/// A text input's text, its runs in order, and its selection: where it started (`anchor`) and where it is
/// (`focus`, the caret), the same where nothing is selected.
#[derive(Clone, Debug, PartialEq)]
pub struct A11yText {
  pub runs: Vec<A11yTextRun>,
  pub anchor: A11yTextPosition,
  pub focus: A11yTextPosition,
}

/// A line as the layout placed it: its top, and its caret positions (index in the shown text, x) in order.
struct Line {
  y: f32,
  stops: Vec<(usize, f32)>,
}

fn lines_of(table: &[(usize, f32, f32)]) -> Vec<Line> {
  let mut lines: Vec<Line> = Vec::new();
  for &(index, x, y) in table {
    match lines.iter_mut().find(|line| (line.y - y).abs() < 0.5) {
      Some(line) => line.stops.push((index, x)),
      None => lines.push(Line {
        y,
        stops: vec![(index, x)],
      }),
    }
  }
  lines.sort_by(|a, b| a.y.total_cmp(&b.y));
  for line in &mut lines {
    line.stops.sort_by_key(|(index, _)| *index);
    line.stops.dedup_by_key(|(index, _)| *index);
  }
  lines
}

fn break_len(rest: &str) -> usize {
  if rest.starts_with("\r\n") {
    2
  } else if rest.starts_with('\n') || rest.starts_with('\r') {
    1
  } else {
    0
  }
}

/// A character of a line: where it starts in the shown text, how long it is, where it is drawn and how wide.
struct Character {
  start: usize,
  len: usize,
  x: f32,
  width: f32,
  /// The next character is at its left.
  leftward: bool,
}

impl A11yText {
  /// `state`'s text, its runs placed from `origin` (where its text coordinates start, in the window's logical
  /// pixels) as `transform` draws them.
  pub(crate) fn of(state: &TextInputState, origin: (f32, f32), transform: Transform2D) -> Self {
    let shown = state.caret_layout_text();
    let table = state.caret_table(usize::MAX);
    let (_, line_height) = state.text_band();
    let mut runs = Vec::new();
    let lines = lines_of(&table);
    for (at, line) in lines.iter().enumerate() {
      let mut characters: Vec<Character> = line
        .stops
        .windows(2)
        .filter(|pair| pair[1].0 > pair[0].0 && shown.is_char_boundary(pair[0].0) && shown.is_char_boundary(pair[1].0))
        .map(|pair| {
          let ((start, x0), (end, x1)) = (pair[0], pair[1]);
          Character {
            start,
            len: end - start,
            x: x0.min(x1),
            width: (x1 - x0).abs(),
            leftward: x1 < x0,
          }
        })
        .collect();
      let Some(&(end, end_x)) = line.stops.last() else {
        continue;
      };
      let first = line.stops.first().map_or(end, |(start, _)| *start);
      // A line that ends in a break holds it, as its last character, of no width.
      let broken = at + 1 < lines.len() && end <= shown.len() && break_len(&shown[end..]) > 0;
      if broken {
        characters.push(Character {
          start: end,
          len: break_len(&shown[end..]),
          x: end_x,
          width: 0.0,
          leftward: false,
        });
      }
      // A character longer than a byte counts says nothing: AccessKit's lengths are bytes.
      characters.retain(|character| character.len <= u8::MAX as usize);
      let left = characters
        .iter()
        .map(|character| character.x)
        .chain(std::iter::once(end_x))
        .fold(f32::INFINITY, f32::min);
      let right = characters
        .iter()
        .map(|character| character.x + character.width)
        .chain(std::iter::once(end_x))
        .fold(f32::NEG_INFINITY, f32::max);
      let chunks: Vec<&[Character]> = if characters.is_empty() {
        vec![&[]]
      } else {
        characters.chunks(RUN_CHARACTERS).collect()
      };
      for (part, chunk) in chunks.into_iter().enumerate() {
        let start = chunk.first().map_or(first, |character| character.start);
        let stop = chunk.last().map_or(first, |character| character.start + character.len);
        let text = shown.get(start..stop).unwrap_or_default().to_owned();
        let (chunk_left, chunk_right) = if part == 0 && chunk.is_empty() {
          (left, right)
        } else {
          (
            chunk.iter().map(|character| character.x).fold(f32::INFINITY, f32::min),
            chunk
              .iter()
              .map(|character| character.x + character.width)
              .fold(f32::NEG_INFINITY, f32::max),
          )
        };
        let (chunk_left, chunk_right) = if chunk_left.is_finite() {
          (chunk_left, chunk_right.max(chunk_left))
        } else {
          (left.min(end_x), right.max(end_x))
        };
        // The way most of it runs: a line of one script is of one way, and a run has one.
        let wide = chunk.iter().filter(|character| character.width > 0.0);
        let leftward = wide.clone().filter(|character| character.leftward).count();
        let right_to_left = leftward * 2 > wide.count();
        let mut word_starts = Vec::new();
        for (index, character) in chunk.iter().enumerate() {
          let this = shown[character.start..]
            .chars()
            .next()
            .is_some_and(|ch| !ch.is_whitespace());
          let before = shown[..character.start].chars().next_back();
          if this && before.is_none_or(char::is_whitespace) {
            word_starts.push(index as u8);
          }
        }
        let bounds = crate::a11y::tree::transformed_box(
          transform,
          [
            origin.0 + chunk_left,
            origin.1 + line.y,
            chunk_right - chunk_left,
            line_height.max(1.0),
          ],
        );
        runs.push(A11yTextRun {
          text,
          start,
          character_lengths: chunk.iter().map(|character| character.len as u8).collect(),
          positions: chunk
            .iter()
            .map(|character| {
              if right_to_left {
                chunk_right - character.x - character.width
              } else {
                character.x - chunk_left
              }
            })
            .collect(),
          widths: chunk.iter().map(|character| character.width).collect(),
          word_starts,
          bounds,
          right_to_left,
          continues: part > 0,
        });
      }
    }
    if runs.is_empty() {
      // Nothing laid out yet, or nothing to say: a run with nothing in it, where the caret can be.
      runs.push(A11yTextRun {
        text: String::new(),
        start: 0,
        character_lengths: Vec::new(),
        positions: Vec::new(),
        widths: Vec::new(),
        word_starts: Vec::new(),
        bounds: crate::a11y::tree::transformed_box(transform, [origin.0, origin.1, 0.0, line_height.max(1.0)]),
        right_to_left: false,
        continues: false,
      });
    }
    let value = state.value();
    let (caret, anchor) = state.controller_selection();
    let mut text = Self {
      runs,
      anchor: A11yTextPosition { run: 0, character: 0 },
      focus: A11yTextPosition { run: 0, character: 0 },
    };
    text.focus = text.position_of(shown_index(&value, &shown, caret));
    text.anchor = text.position_of(shown_index(&value, &shown, anchor.unwrap_or(caret)));
    text
  }

  /// The place of `index`, a byte of the shown text: in the run that holds it, or at the end of the one it ends.
  /// A place where a wrapped line goes on is the next line's start.
  pub fn position_of(&self, index: usize) -> A11yTextPosition {
    for (run_at, run) in self.runs.iter().enumerate() {
      let end = run.start + run.text.len();
      let last = run_at + 1 == self.runs.len();
      let next_starts_here = self.runs.get(run_at + 1).is_some_and(|next| next.start == end);
      if index >= run.start && (index < end || (index == end && (last || !next_starts_here))) {
        let mut character = 0;
        let mut at = run.start;
        for len in &run.character_lengths {
          if at >= index {
            break;
          }
          at += *len as usize;
          character += 1;
        }
        return A11yTextPosition { run: run_at, character };
      }
    }
    let last = self.runs.len().saturating_sub(1);
    A11yTextPosition {
      run: last,
      character: self.runs.get(last).map_or(0, |run| run.character_lengths.len()),
    }
  }

  /// The byte of the shown text at `position`.
  pub fn index_of(&self, position: A11yTextPosition) -> usize {
    let Some(run) = self.runs.get(position.run) else {
      return self.runs.last().map_or(0, |run| run.start + run.text.len());
    };
    run.start
      + run
        .character_lengths
        .iter()
        .take(position.character)
        .map(|len| *len as usize)
        .sum::<usize>()
  }
}

/// `index`, a byte of `value`, as the byte of `shown` at the same character: the same where the input shows its
/// value as it is, its mask's character for a password.
pub(crate) fn shown_index(value: &str, shown: &str, index: usize) -> usize {
  if value == shown {
    return index.min(shown.len());
  }
  let characters = value
    .get(..index)
    .map_or(value.chars().count(), |before| before.chars().count());
  shown.char_indices().nth(characters).map_or(shown.len(), |(at, _)| at)
}

/// `index`, a byte of `shown`, as the byte of `value` at the same character.
pub(crate) fn value_index(value: &str, shown: &str, index: usize) -> usize {
  shown_index(shown, value, index)
}

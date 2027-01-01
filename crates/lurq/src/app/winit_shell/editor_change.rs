//! What changed between two texts of an input, and places in a text as Java counts them.
//!
//! Android's editor tells the whole text after each change; see `editor_sync`. iOS tells a change to the text it
//! knows, which the input's may have left by then; see `ios_text`.

use std::ops::Range;

/// The part of `before` that is not in `after`, and what `after` has in its place. `caret` is where the caret is in
/// `after`: among equal letters it says which one was typed or deleted.
pub(super) fn change<'a>(before: &str, after: &'a str, caret: usize) -> (Range<usize>, &'a str) {
  // What follows the caret was there before, but for a correction the caret is not at the end of.
  let end = after
    .get(caret..)
    .filter(|rest| before.ends_with(rest))
    .map_or(0, str::len);
  let (one, other) = (&before[..before.len() - end], &after[..after.len() - end]);
  let start = shared(one.chars(), other.chars());
  let end = end + shared(one[start..].chars().rev(), other[start..].chars().rev());
  (start..before.len() - end, &after[start..after.len() - end])
}

/// Where a range of `before` is in `after`, the text that became of it; `None` when an end of the range is inside
/// what changed. `caret` is where the caret is in `after`. What is put in at an end of the range is left out of it,
/// and a place the change is at goes after it, as a caret does.
#[cfg(any(target_os = "ios", test))]
pub(super) fn carried(before: &str, after: &str, caret: usize, range: Range<usize>) -> Option<Range<usize>> {
  if before == after {
    return Some(range);
  }
  let (gone, put) = change(before, after, caret);
  let under = |at: usize| (at <= gone.start).then_some(at);
  let over = |at: usize| (at >= gone.end).then(|| at - gone.end + gone.start + put.len());
  let start = over(range.start).or_else(|| under(range.start))?;
  let end = if range.is_empty() {
    start
  } else {
    under(range.end).or_else(|| over(range.end))?
  };
  Some(start..end)
}

/// The bytes of the letters both begin with.
fn shared(one: impl Iterator<Item = char>, other: impl Iterator<Item = char>) -> usize {
  one
    .zip(other)
    .take_while(|(one, other)| one == other)
    .map(|(one, _)| one.len_utf8())
    .sum()
}

/// How many UTF-16 units come before `byte`.
#[cfg(any(target_os = "android", test))]
pub(super) fn utf16_of(text: &str, byte: usize) -> usize {
  text
    .char_indices()
    .take_while(|(at, _)| *at < byte)
    .map(|(_, letter)| letter.len_utf16())
    .sum()
}

/// The byte a place in UTF-16 units is at; one in the middle of a character, or past the end, is the next there is.
#[cfg(any(target_os = "android", test))]
pub(super) fn byte_of(text: &str, utf16: usize) -> usize {
  let mut units = 0;
  for (at, letter) in text.char_indices() {
    if units >= utf16 {
      return at;
    }
    units += letter.len_utf16();
  }
  text.len()
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_change_is_the_part_that_differs() {
    for (before, after, caret, range, text) in [
      ("", "п", 2, 0..0, "п"),
      ("превет мир", "привет мир", 12, 4..6, "и"),
      ("aaa", "aaaa", 4, 3..3, "a"),
      ("aaa", "aaaa", 2, 1..1, "a"),
      ("aaaa", "aaa", 3, 3..4, ""),
      ("aaaa", "aaa", 1, 1..2, ""),
      ("a👍b", "a👎b", 5, 1..5, "👎"),
      ("abab", "ab", 2, 2..4, ""),
      ("same", "same", 1, 1..1, ""),
      ("one two", "one, two", 8, 3..3, ","),
    ] {
      let (found, put) = change(before, after, caret);
      assert_eq!((found.clone(), put), (range, text), "{before:?} to {after:?}, {caret}");
      let mut made = before.to_owned();
      made.replace_range(found, put);
      assert_eq!(made, after);
    }
  }

  #[test]
  fn a_range_is_carried_into_the_text_that_became_of_its_own() {
    for (before, after, caret, range, carried_to) in [
      // Nothing changed.
      ("one", "one", 3, 1..2, Some(1..2)),
      // A line break the copy did not have: after it is later, before it is where it was.
      ("ab-", "ab\n-", 4, 2..3, Some(3..4)),
      ("ab-", "ab\n-", 4, 0..2, Some(0..2)),
      ("ab", "ab\n", 3, 2..2, Some(3..3)),
      // A mark taken away: `# ` made a heading of the line.
      ("one\n# two", "one\ntwo", 7, 6..9, Some(4..7)),
      ("one\n# two", "one\ntwo", 7, 0..3, Some(0..3)),
      // An end inside what is gone is nowhere.
      ("one two three", "one three", 4, 5..13, None),
      // The input was emptied, as a message that is sent is.
      ("hello\nwo", "", 0, 6..8, None),
      ("привіт світ", "привіт, світ", 13, 13..21, Some(14..22)),
    ] {
      assert_eq!(
        carried(before, after, caret, range.clone()),
        carried_to,
        "{range:?} of {before:?} in {after:?}"
      );
    }
  }

  #[test]
  fn places_are_counted_in_utf16_units_and_in_bytes() {
    let text = "é😀я";
    for (byte, utf16) in [(0, 0), (2, 1), (6, 3), (8, 4)] {
      assert_eq!(utf16_of(text, byte), utf16);
      assert_eq!(byte_of(text, utf16), byte);
    }
    assert_eq!(byte_of(text, 2), 6, "in the middle of the emoji: the next place");
    assert_eq!(byte_of(text, 99), text.len());
  }
}

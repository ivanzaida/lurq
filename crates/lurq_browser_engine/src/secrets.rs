//! What was written in a page's fields for passwords, codes and cards (`js/secrets.js`), for no agent to be told of it.

use std::{
  borrow::Cow,
  collections::VecDeque,
  ops::Range,
  sync::{Arc, Mutex},
};

use serde_json::Value;

/// Run in each document in a world of its own.
pub(crate) const WATCHES: &str = include_str!("js/secrets.js");
/// What stands in the place of a secret.
const HIDDEN: &str = "•••";
/// Of fewer characters a value is looked for nowhere: a page is full of them.
const SHORT: usize = 4;
/// A page may fill fields without end.
const MOST: usize = 200;
/// An address within an address within an address.
const ENCODED: usize = 3;
/// The digits of a card's number.
const CARD: std::ops::RangeInclusive<usize> = 12..=19;

/// In small letters, for a page may show it in capitals.
struct Secret {
  field: String,
  chars: Vec<char>,
  /// The fewest characters of it that the field held as it was typed.
  least: usize,
  /// The person did, and not the page.
  is_typed: bool,
  /// The last entry of the journal of the document it was typed in: what a page showed of it on its way is not looked
  /// for after.
  until: Option<u64>,
}

#[derive(Default)]
struct Known {
  secrets: VecDeque<Secret>,
  /// What the agent wrote.
  own: VecDeque<Vec<char>>,
}

/// Its clones are the same. It lives as long as its page, and nothing writes out what is in it.
#[doc(hidden)]
#[derive(Clone, Default)]
pub struct Secrets(Arc<Mutex<Known>>);

impl std::fmt::Debug for Secrets {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_str("Secrets")
  }
}

/// What the documents of a page say of their fields.
#[doc(hidden)]
#[derive(Default)]
pub struct Held {
  /// Those that hold what the agent did not write: the document of each and its number there. On Windows the number is
  /// the page's own (`backendNodeId`), and those of other sites' frames are left out.
  pub fields: Vec<(String, u64)>,
  /// Whether one of them is in the picture that was asked about.
  pub is_seen: bool,
  /// What each document shows there, in its order.
  pub texts: Vec<Vec<String>>,
}

fn small(letter: char) -> char {
  letter.to_lowercase().next().unwrap_or(letter)
}

fn folded(text: &str) -> Vec<char> {
  text.chars().map(small).collect()
}

fn bare(chars: &[char]) -> Vec<char> {
  chars
    .iter()
    .copied()
    .filter(|letter| letter.is_alphanumeric())
    .collect()
}

/// The other ways a page writes a card's number: in one, and in groups with a space or a dash between.
fn ways_of(chars: &[char]) -> Vec<Vec<char>> {
  let digits: Vec<char> = chars.iter().copied().filter(char::is_ascii_digit).collect();
  let is_number = chars.iter().all(|at| at.is_ascii_digit() || [' ', '-'].contains(at));
  if !is_number || !CARD.contains(&digits.len()) {
    return Vec::new();
  }
  let ends: &[usize] = match digits.len() {
    15 => &[4, 10],
    _ => &[4, 8, 12, 16],
  };
  let grouped = |by: char| {
    let mut said = Vec::new();
    for (at, digit) in digits.iter().enumerate() {
      said.extend(ends.contains(&at).then_some(by));
      said.push(*digit);
    }
    said
  };
  let mut ways = vec![digits.clone(), grouped(' '), grouped('-')];
  ways.retain(|way| way != chars);
  ways
}

/// The letters of a text, each with where it begins in it; the last place is the end.
struct Letters {
  chars: Vec<char>,
  at: Vec<usize>,
}

impl Letters {
  fn of(text: &str) -> Self {
    let (mut at, chars): (Vec<_>, Vec<_>) = text.char_indices().map(|(at, letter)| (at, small(letter))).unzip();
    at.push(text.len());
    Self { chars, at }
  }

  /// The byte that `%40` stands for.
  fn byte(&self, from: usize) -> Option<u8> {
    let [sign, high, low] = self.chars.get(from..from + 3)? else {
      return None;
    };
    let digit = |of: &char| of.to_digit(16);
    (*sign == '%').then_some((digit(high)? * 16 + digit(low)?) as u8)
  }

  /// Once decoded, of an address and of JSON. `None` where nothing in it is encoded.
  fn decoded(&self) -> Option<Self> {
    let mut read = Self {
      chars: Vec::with_capacity(self.chars.len()),
      at: Vec::with_capacity(self.at.len()),
    };
    let (mut from, mut is_other) = (0, false);
    while let Some(letter) = self.chars.get(from) {
      let bytes: Vec<_> = (from..).step_by(3).map_while(|from| self.byte(from)).collect();
      let text = std::str::from_utf8(&bytes).or_else(|error| std::str::from_utf8(&bytes[..error.valid_up_to()]));
      if let Some(text) = text.ok().filter(|text| !text.is_empty()) {
        for (at, letter) in text.char_indices() {
          read.chars.push(small(letter));
          read.at.push(self.at[from + at * 3]);
        }
        (from, is_other) = (from + text.len() * 3, true);
        continue;
      }
      // A page of an older encoding.
      if let Some(byte) = bytes.first() {
        read.chars.push(small(char::from(*byte)));
        read.at.push(self.at[from]);
        (from, is_other) = (from + 3, true);
        continue;
      }
      let escaped = self
        .chars
        .get(from + 1)
        .filter(|next| *letter == '\\' && "\"\\/".contains(**next));
      read.chars.push(*escaped.unwrap_or(letter));
      read.at.push(self.at[from]);
      from += if escaped.is_some() { 2 } else { 1 };
      is_other |= escaped.is_some();
    }
    read.at.push(*self.at.last()?);
    is_other.then_some(read)
  }

  /// How many letters of `wanted` are at a place.
  fn common(&self, from: usize, wanted: &[char]) -> usize {
    // A form writes a space as a plus.
    let is = |(here, wanted): &(&char, &char)| here == wanted || (**here == '+' && **wanted == ' ');
    self.chars[from..].iter().zip(wanted).take_while(is).count()
  }

  fn all(&self, wanted: &[char]) -> Vec<Range<usize>> {
    let is = |from: &usize| !wanted.is_empty() && self.common(*from, wanted) == wanted.len();
    let places = (0..self.chars.len()).filter(is);
    places.map(|from| self.at[from]..self.at[from + wanted.len()]).collect()
  }
}

impl Secret {
  /// How many letters from a place on are of the secret: all of it, or what the field held on the way to it, where that
  /// stands alone. `edges` are where a text of its own begins or ends.
  fn at(&self, text: &Letters, from: usize, has_parts: bool, edges: &[usize]) -> usize {
    let common = text.common(from, &self.chars);
    if common == self.chars.len() {
      return common;
    }
    let is_apart = |at: usize, beside: Option<&char>| {
      edges.contains(&text.at[at]) || beside.is_none_or(|letter| !letter.is_alphanumeric())
    };
    let before = from.checked_sub(1).and_then(|before| text.chars.get(before));
    let is_part = has_parts
      && common >= self.least.max(SHORT)
      && is_apart(from, before)
      && is_apart(from + common, text.chars.get(from + common));
    if is_part { common } else { 0 }
  }
}

impl Known {
  fn is_own(&self, value: &[char]) -> bool {
    let value = bare(value);
    let is = |own: &Vec<char>| {
      let own = bare(own);
      own == value || value.len() >= SHORT && own.starts_with(&value)
    };
    !value.is_empty() && self.own.iter().any(is)
  }

  fn wrote(&mut self, text: Vec<char>) {
    match self.own.back_mut() {
      Some(last) if text.starts_with(last) => *last = text,
      Some(last) if last.starts_with(&text) => {}
      _ => self.own.push_back(text),
    }
    if self.own.len() > MOST {
      self.own.pop_front();
    }
  }

  fn keep(&mut self, field: &str, chars: Vec<char>, is_typed: bool) {
    if let Some(last) = self.secrets.iter_mut().rev().find(|secret| secret.field == field) {
      if chars.starts_with(&last.chars) {
        last.chars = chars;
        last.is_typed |= is_typed;
        return;
      }
      if last.chars.starts_with(&chars) {
        last.least = last.least.min(chars.len());
        return;
      }
    }
    self.secrets.push_back(Secret {
      field: field.to_owned(),
      least: chars.len(),
      chars,
      is_typed,
      until: None,
    });
    if self.secrets.len() > MOST {
      let first = self.secrets.iter().position(|secret| !secret.is_typed);
      self.secrets.remove(first.unwrap_or_default());
    }
  }

  /// Where a text says one, by its bytes. `entry` is its number, where it is of the journal.
  fn places(&self, text: &str, entry: Option<u64>, edges: &[usize]) -> Vec<Range<usize>> {
    let mut found: Vec<Range<usize>> = Vec::new();
    let mut read = Some(Letters::of(text));
    for _ in 0..=ENCODED {
      let Some(letters) = read else { break };
      let mut from = 0;
      while from < letters.chars.len() {
        let of = |secret: &Secret| {
          let has_parts = secret
            .until
            .is_none_or(|until| entry.is_some_and(|entry| entry <= until));
          let is_long = secret.chars.len() >= SHORT;
          if is_long {
            secret.at(&letters, from, has_parts, edges)
          } else {
            0
          }
        };
        let most = self.secrets.iter().map(of).max().unwrap_or_default();
        if most > 0 {
          found.push(letters.at[from]..letters.at[from + most]);
        }
        from += most.max(1);
      }
      read = letters.decoded();
    }
    if !found.is_empty() {
      // What the agent wrote it may read, and it is not told by dots which word of its own was right.
      let letters = Letters::of(text);
      let own: Vec<_> = self.own.iter().flat_map(|own| letters.all(own)).collect();
      found.retain(|place| !own.iter().any(|own| own.start <= place.start && place.end <= own.end));
      found.sort_by_key(|place| place.start);
    }
    found
  }
}

/// `places` are in their order, and may lie over each other. `text` begins at `begin` of what they are of.
fn without(text: &str, begin: usize, places: &[Range<usize>]) -> String {
  let (mut said, mut from) = (String::with_capacity(text.len()), 0);
  let within = |at: usize| at.saturating_sub(begin).min(text.len());
  for place in places
    .iter()
    .filter(|place| place.end > begin && place.start < begin + text.len())
  {
    let (start, end) = (within(place.start), within(place.end));
    if start > from || (from == 0 && place.start >= begin) {
      said += &text[from..start];
      said += HIDDEN;
    }
    from = from.max(end);
  }
  said + &text[from..]
}

impl Secrets {
  /// What a field holds now, as the script says it. Whether it is a secret.
  pub(crate) fn hear(&self, said: &Value) -> bool {
    let (Some(field), Some(value)) = (said["field"].as_str(), said["value"].as_str()) else {
      return false;
    };
    let mut known = self.0.lock().unwrap();
    let chars = folded(value);
    if said["by"] == "agent" {
      known.wrote(chars);
      return false;
    }
    if said["by"] == "page" && known.is_own(&chars) {
      return false;
    }
    let is_typed = said["by"] == "person";
    for (number, way) in ways_of(&chars).into_iter().enumerate() {
      known.keep(&format!("{field} {number}"), way, is_typed);
    }
    known.keep(field, chars, is_typed);
    true
  }

  /// Takes in what a document answers (`lurqHeld`), and gives those of its fields that hold a secret.
  pub(crate) fn learn<'a>(&self, said: &'a Value) -> Vec<&'a Value> {
    let fields = said["fields"].as_array().into_iter().flatten();
    fields.filter(|field| self.hear(field)).collect()
  }

  /// Another document is in the page. `mark` is the journal's.
  pub(crate) fn is_left(&self, mark: u64) {
    for secret in &mut self.0.lock().unwrap().secrets {
      secret.until.get_or_insert(mark);
    }
  }

  /// The agent wrote it, or sent the page there.
  pub fn wrote(&self, text: &str) {
    if !text.is_empty() {
      self.0.lock().unwrap().wrote(folded(text));
    }
  }

  /// A text of the page as it is now.
  pub fn clean<'a>(&self, text: &'a str) -> Cow<'a, str> {
    self.cleaned(text, None)
  }

  /// One of the page's journal, by its number.
  pub fn clean_entry<'a>(&self, number: u64, text: &'a str) -> Cow<'a, str> {
    self.cleaned(text, Some(number))
  }

  fn cleaned<'a>(&self, text: &'a str, entry: Option<u64>) -> Cow<'a, str> {
    let places = self.0.lock().unwrap().places(text, entry, &[]);
    match places.is_empty() {
      true => Cow::Borrowed(text),
      false => Cow::Owned(without(text, 0, &places)),
    }
  }

  fn over(&self, texts: &[String]) -> (Vec<usize>, Vec<Range<usize>>) {
    let known = self.0.lock().unwrap();
    if known.secrets.is_empty() {
      return Default::default();
    }
    let begin = |at: &mut usize, text: &String| Some(std::mem::replace(at, *at + text.len()));
    let edges: Vec<_> = texts.iter().scan(0, begin).collect();
    let places = known.places(&texts.concat(), None, &edges);
    (edges, places)
  }

  /// Texts that follow each other: a page may have each letter in an element of its own.
  pub fn clean_all(&self, texts: &mut [String]) {
    let (edges, places) = self.over(texts);
    if !places.is_empty() {
      for (text, begin) in texts.iter_mut().zip(edges) {
        *text = without(text, begin, &places);
      }
    }
  }

  /// Whether a secret is in texts that follow each other.
  pub fn are_in(&self, texts: &[String]) -> bool {
    !self.over(texts).1.is_empty()
  }
}

#[cfg(test)]
mod tests {
  use serde_json::json;

  use super::*;

  fn typed(all: &[&str]) -> Secrets {
    let secrets = Secrets::default();
    for (number, value) in all.iter().enumerate() {
      assert!(secrets.hear(&json!({ "field": format!("{number}"), "value": value, "by": "person" })));
    }
    secrets
  }

  #[test]
  fn it_is_left_out_wherever_a_text_says_it() {
    let secrets = typed(&["hunter2", "p@ss wörd&1", "a\"b\\c"]);
    for (text, said) in [
      ("nothing of it", "nothing of it"),
      ("", ""),
      ("hunter2", "•••"),
      ("it is Hunter2, or hunter22hunter2", "it is •••, or •••2•••"),
      ("/in?p=p%40ss+w%C3%B6rd%261&x=1", "/in?p=•••&x=1"),
      ("/in?p=p%40ss%20w%c3%b6rd%261", "/in?p=•••"),
      ("/in?p=p%40ss+w%F6rd%261", "/in?p=•••"),
      (
        "/to?next=%2Fin%3Fp%3Dp%2540ss%2Bw%25C3%25B6rd%25261",
        "/to?next=%2Fin%3Fp%3D•••",
      ),
      ("p@ss%20wörd&1 100% %zz", "••• 100% %zz"),
      (r#"{"p":"a\"b\\c"}"#, r#"{"p":"•••"}"#),
      ("пароль hunter2 тут", "пароль ••• тут"),
      ("hunter", "hunter"),
    ] {
      assert_eq!(secrets.clean(text), said, "{text}");
    }
  }

  #[test]
  fn letters_apart_are_one_text() {
    let secrets = typed(&["hunter2"]);
    let all = |texts: &[&str]| texts.iter().map(|text| text.to_string()).collect::<Vec<_>>();
    let mut texts = all(&["is h", "u", "nter", "2", "", " so", "hunter2"]);
    assert!(secrets.are_in(&texts));
    secrets.clean_all(&mut texts);
    assert_eq!(texts, ["is •••", "", "", "", "", " so", "•••"]);
    assert!(!secrets.are_in(&all(&["hunt", "ed 2"])));
  }

  #[test]
  fn what_it_was_on_its_way_is_a_secret_while_its_document_is_there() {
    let secrets = Secrets::default();
    for value in ["h", "hu", "hun", "hunt", "hunte", "hunter"] {
      secrets.hear(&json!({ "field": "a", "value": value, "by": "person" }));
    }
    assert_eq!(
      secrets.clean("hun hunt hunte hunting shunt"),
      "hun ••• ••• hunting shunt"
    );
    secrets.is_left(7);
    assert_eq!(secrets.clean("hunt hunter"), "hunt •••");
    assert_eq!(secrets.clean_entry(7, "hunt"), "•••");
    assert_eq!(secrets.clean_entry(8, "hunt"), "hunt");
    // Given whole, it never was a part of itself.
    assert_eq!(typed(&["hunter2"]).clean("hunter"), "hunter");
  }

  #[test]
  fn what_is_short_is_looked_for_nowhere() {
    assert_eq!(typed(&["e", "12", "abc"]).clean("the 12 abc"), "the 12 abc");
  }

  #[test]
  fn a_cards_number_is_found_however_it_is_grouped() {
    for typed_as in ["4111111111111111", "4111 1111 1111 1111", "4111-1111-1111-1111"] {
      let secrets = typed(&[typed_as]);
      for shown in ["4111111111111111", "4111 1111 1111 1111", "4111-1111-1111-1111"] {
        assert_eq!(secrets.clean(&format!("card {shown}.")), "card •••.", "{typed_as}");
      }
      assert_eq!(secrets.clean("ends in 1111"), "ends in 1111");
    }
    assert_eq!(typed(&["378282246310005"]).clean("3782 822463 10005"), "•••");
    // Too short for a card's.
    assert_eq!(typed(&["12345678"]).clean("1234 5678"), "1234 5678");
  }

  #[test]
  fn what_the_agent_wrote_it_reads() {
    let secrets = typed(&["hunter2"]);
    // A list of guesses is given back as it was written: no dots say which of them is right.
    secrets.wrote("letmein hunter2 qwerty");
    assert_eq!(
      secrets.clean("found: letmein hunter2 qwerty; hunter2"),
      "found: letmein hunter2 qwerty; •••"
    );
    let own = |value: &str, by: &str| secrets.hear(&json!({ "field": "b", "value": value, "by": by }));
    assert!(!own("opensesame", "agent"));
    assert!(!own("open-sesame", "page"));
    assert!(own("another", "page") && own("opensesame", "person"));
  }

  #[test]
  fn it_is_in_no_debug() {
    assert_eq!(format!("{:?}", typed(&["hunter2"])), "Secrets");
  }
}

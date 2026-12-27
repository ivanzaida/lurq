//! How the selected texts of several nodes join into the copied text: one
//! line per visual line, its texts in x order with a space between them.
//!
//! A visual line is the texts drawn side by side: their boxes share some
//! height and no width. The cells of a table row are one line however tall
//! each cell is and wherever its words sit in it; paragraphs stacked in a
//! column, or texts stacked beside a taller one, are lines of their own.
//! An empty text with nothing beside it is an empty line between them.

/// The gap, in logical pixels, below which two boxes count as touching, not
/// overlapping, and two texts as joined, not apart.
const EPSILON: f32 = 1.0;

/// The selected text of one node and where it is drawn.
pub(super) struct SelectedTextFragment {
  /// The left and right of the selection's laid-out lines.
  pub(super) x: f32,
  pub(super) end_x: f32,
  /// The top and bottom of the node's box.
  pub(super) top: f32,
  pub(super) bottom: f32,
  pub(super) text: String,
}

impl SelectedTextFragment {
  /// Whether `other` is drawn beside this fragment, on the same visual line.
  fn beside(&self, other: &Self) -> bool {
    overlap(self.top, self.bottom, other.top, other.bottom) && !overlap(self.x, self.end_x, other.x, other.end_x)
  }
}

fn overlap(start: f32, end: f32, other_start: f32, other_end: f32) -> bool {
  start < other_end - EPSILON && other_start < end - EPSILON
}

/// The copied text of `fragments`, in reading order.
pub(super) fn join_selected_text(fragments: Vec<SelectedTextFragment>) -> String {
  let (empty, mut said): (Vec<_>, Vec<_>) = fragments.into_iter().partition(|fragment| fragment.text.is_empty());
  said.sort_by(|a, b| a.top.total_cmp(&b.top).then(a.x.total_cmp(&b.x)));
  let blank = blank_lines(empty, &said);
  let mut lines: Vec<Vec<SelectedTextFragment>> = Vec::new();
  for fragment in said {
    match lines.last_mut() {
      Some(line) if line.iter().all(|other| fragment.beside(other)) => line.push(fragment),
      _ => lines.push(vec![fragment]),
    }
  }
  for blank in blank {
    let at = lines.partition_point(|line| line[0].top < blank.top);
    lines.insert(at, vec![blank]);
  }

  let mut selected = String::new();
  for (index, line) in lines.iter_mut().enumerate() {
    if index > 0 {
      selected.push('\n');
    }
    line.sort_by(|a, b| a.x.total_cmp(&b.x));
    let mut previous_end_x: Option<f32> = None;
    for fragment in line.iter() {
      if let Some(end_x) = previous_end_x
        && fragment.x - end_x > EPSILON
        && !selected.chars().last().is_some_and(char::is_whitespace)
        && !fragment.text.chars().next().is_some_and(char::is_whitespace)
      {
        selected.push(' ');
      }
      selected.push_str(&fragment.text);
      previous_end_x = Some(fragment.end_x);
    }
  }
  selected
}

/// The texts of `empty` that are empty lines among `said`: those between the first and the last of them with nothing
/// said at their height, one for each height.
fn blank_lines(mut empty: Vec<SelectedTextFragment>, said: &[SelectedTextFragment]) -> Vec<SelectedTextFragment> {
  let level = |a: &SelectedTextFragment, b: &SelectedTextFragment| overlap(a.top, a.bottom, b.top, b.bottom);
  let first = said.iter().map(|fragment| fragment.top).fold(f32::INFINITY, f32::min);
  let last = said
    .iter()
    .map(|fragment| fragment.top)
    .fold(f32::NEG_INFINITY, f32::max);
  empty.sort_by(|a, b| a.top.total_cmp(&b.top));
  let mut blank: Vec<SelectedTextFragment> = Vec::new();
  for fragment in empty {
    let takes_room = fragment.bottom - fragment.top > EPSILON;
    let is_between = first < fragment.top && fragment.top < last;
    if takes_room
      && is_between
      && !said.iter().any(|other| level(&fragment, other))
      && !blank.last().is_some_and(|other| level(&fragment, other))
    {
      blank.push(fragment);
    }
  }
  blank
}

#[cfg(test)]
mod tests {
  use super::{SelectedTextFragment, join_selected_text};

  fn fragment(text: &str, [x, top, end_x, bottom]: [f32; 4]) -> SelectedTextFragment {
    SelectedTextFragment {
      x,
      end_x,
      top,
      bottom,
      text: text.to_owned(),
    }
  }

  #[test]
  fn texts_stacked_beside_a_taller_text_keep_their_own_lines() {
    let copied = join_selected_text(vec![
      fragment("third", [200.0, 40.0, 260.0, 60.0]),
      fragment("tall", [0.0, 0.0, 100.0, 60.0]),
      fragment("second", [200.0, 20.0, 260.0, 40.0]),
      fragment("first", [200.0, 0.0, 260.0, 20.0]),
    ]);
    assert_eq!(copied, "tall first\nsecond\nthird");
  }

  #[test]
  fn an_empty_text_is_a_line_where_nothing_is_said_at_its_height() {
    let copied = join_selected_text(vec![
      fragment("", [0.0, 0.0, 0.0, 20.0]),
      fragment("first", [0.0, 20.0, 50.0, 40.0]),
      fragment("", [60.0, 20.0, 60.0, 40.0]),
      fragment("", [0.0, 40.0, 0.0, 60.0]),
      fragment("", [60.0, 42.0, 60.0, 58.0]),
      fragment("", [0.0, 60.0, 0.0, 60.0]),
      fragment("last", [0.0, 60.0, 50.0, 80.0]),
      fragment("", [0.0, 80.0, 0.0, 100.0]),
    ]);
    assert_eq!(copied, "first\n\nlast");
  }

  #[test]
  fn boxes_that_only_touch_are_lines_of_their_own() {
    let copied = join_selected_text(vec![
      fragment("below", [0.0, 20.0, 50.0, 40.0]),
      fragment("above", [60.0, 0.0, 110.0, 20.5]),
    ]);
    assert_eq!(copied, "above\nbelow");
  }
}

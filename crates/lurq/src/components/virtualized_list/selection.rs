//! The rows a text selection runs over: they stay built out of the view, so that what is selected is copied whole.

use std::{collections::HashSet, ops::RangeInclusive, sync::Arc};

use parking_lot::Mutex;

use super::VirtualizedRuntime;
use crate::{core::Signal, node::selected_rows::SelectedRows};

/// How many rows a selection has built in one render at the most, of those that never were.
const MEASURE_CHUNK: usize = 256;

/// A selection from one row to another, by their keys: from the first row, or to the last, where there is none.
#[derive(PartialEq)]
pub(super) struct SelectedSpan {
  first: Option<String>,
  last: Option<String>,
}

/// The list as the runtime tells it of the selection.
pub(super) struct ListSelection<T> {
  pub(super) runtime: Arc<Mutex<VirtualizedRuntime<T>>>,
  pub(super) revision: Signal<u64>,
}

impl<T: Send + Sync> SelectedRows for ListSelection<T> {
  fn select_rows(&self, first: Option<&str>, last: Option<&str>) {
    let span = SelectedSpan {
      first: first.map(str::to_owned),
      last: last.map(str::to_owned),
    };
    let is_missing = {
      let mut runtime = self.runtime.lock();
      if runtime.selected_span.as_ref() == Some(&span) {
        return;
      }
      runtime.selected_span = Some(span);
      runtime.selected_rows_missing()
    };
    if is_missing {
      self.revision.update(|value| *value = value.wrapping_add(1));
    }
  }
}

impl<T> VirtualizedRuntime<T> {
  /// The rows a text selection keeps built, `held` being the keys of those built now that are in one: these, and
  /// those between the ends of the selection, the ones never built a chunk at a time.
  pub(super) fn rows_in_selection(&mut self, held: &HashSet<String>) -> Vec<usize> {
    if held.is_empty() {
      self.selected_span = None;
      return Vec::new();
    }
    let ends_held = self.selected_span.as_ref().is_some_and(|span| {
      let is_held = |end: &Option<String>| end.as_ref().is_none_or(|key| held.contains(key));
      is_held(&span.first) && is_held(&span.last)
    });
    if !ends_held {
      self.selected_span = None;
    }
    let mut rows: Vec<usize> = (0..self.order.len())
      .filter(|row| held.contains(&self.order[*row]))
      .collect();
    if let Some(span) = self.span_rows() {
      let (built, missing): (Vec<usize>, Vec<usize>) = span.partition(|row| self.is_built(*row));
      rows.extend(built);
      rows.extend(missing.into_iter().take(MEASURE_CHUNK));
    }
    rows
  }

  /// Whether the selection runs over rows that are not built yet.
  pub(super) fn selected_rows_missing(&self) -> bool {
    self
      .span_rows()
      .is_some_and(|mut rows| rows.any(|row| !self.is_built(row)))
  }

  fn is_built(&self, row: usize) -> bool {
    self.rendered_refs.contains_key(&self.order[row])
  }

  fn span_rows(&self) -> Option<RangeInclusive<usize>> {
    let span = self.selected_span.as_ref()?;
    let row_of = |key: &String| self.order.iter().position(|row| row == key);
    let first = match &span.first {
      Some(key) => row_of(key)?,
      None => 0,
    };
    let last = match &span.last {
      Some(key) => row_of(key)?,
      None => self.order.len().checked_sub(1)?,
    };
    Some(first.min(last)..=first.max(last))
  }
}

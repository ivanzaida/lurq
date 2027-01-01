//! What a change of the items, or of a row's height, does to what the list knows of its rows: their keys, their
//! heights and their tops. A chat being written changes its last row all the time, and a log grows at its end, so
//! rows replaced in their places and rows added at the end cost work for these rows alone, however long the list is;
//! what is left for every row is a comparison and a sum.

use std::{
  collections::HashMap,
  fmt::{Display, Write},
  sync::Arc,
};

use super::{BootstrapRestore, RowEstimate, ShownFirst, VirtualizedRuntime};
use crate::layout::layout_kind::ScrollState;

/// In `VirtualizedRuntime::estimates`, a row whose estimate was not asked for yet.
const NOT_ASKED: f32 = f32::NAN;

/// The first place where the lists differ, `None` where they are the same.
fn first_difference<T: PartialEq>(old: &[T], new: &[T]) -> Option<usize> {
  old
    .iter()
    .zip(new)
    .position(|(old, new)| old != new)
    .or_else(|| (old.len() != new.len()).then(|| old.len().min(new.len())))
}

impl<T: PartialEq> VirtualizedRuntime<T> {
  /// The first row in which `items` differ from those the list has, `None` where they are the same. The same items in
  /// a new allocation (a parent's render that built an identical list) are taken, so that the next compare is of two
  /// pointers.
  pub(super) fn first_changed_row(&mut self, items: &Arc<Vec<T>>) -> Option<usize> {
    if Arc::ptr_eq(&self.items_snapshot, items) {
      return None;
    }
    let first = first_difference(&self.items_snapshot, items);
    if first.is_none() {
      self.items_snapshot = items.clone();
    }
    first
  }

  /// Takes `items`, which differ from those the list has from the row `first` on. Returns the first row in view, with
  /// its top before the change, where the list is to keep it in its place.
  pub(super) fn change_items<K: Display>(
    &mut self,
    items: &Arc<Vec<T>>,
    first: usize,
    key_fn: &impl Fn(&T) -> K,
    scroll_requested: bool,
    scroll_state: &ScrollState,
  ) -> Option<ShownFirst> {
    let in_place = self.replaced_in_place(items, first, key_fn);
    // What a list is for: a row added, a page loaded. Nothing went wrong.
    tracing::debug!(
      target: "lurq::vlist",
      "items changed in place: old_len={} new_len={} first_changed={first} keys_kept={} scroll_y={:.1}",
      self.order.len(),
      items.len(),
      in_place.is_some(),
      scroll_state.scroll_y(),
    );
    let kept_row = match in_place {
      Some(replaced) => {
        let grows = items.len() > self.order.len();
        let kept_row = (grows && !scroll_requested)
          .then(|| self.first_in_view(scroll_state))
          .flatten();
        self.replace_and_append(items, &replaced, key_fn);
        self.prefix_dirty_from(first);
        kept_row
      }
      None => {
        let kept_row = self.rearrange(items, key_fn, scroll_requested, scroll_state);
        self.prefix_dirty_from(0);
        kept_row
      }
    };
    self.items_snapshot = items.clone();
    kept_row
  }

  /// The rows whose items were replaced under the same keys, where every row the list had is still in its place, and
  /// others were added after them at the most. `None` where a row went, came between others or moved.
  fn replaced_in_place<K: Display>(&self, items: &[T], first: usize, key_fn: &impl Fn(&T) -> K) -> Option<Vec<usize>> {
    if items.len() < self.order.len() {
      return None;
    }
    let mut replaced = Vec::new();
    let mut key = String::new();
    for (row, known) in self.order.iter().enumerate().skip(first) {
      if self.items_snapshot[row] == items[row] {
        continue;
      }
      key.clear();
      // A `String` takes whatever is written to it.
      let _ = write!(key, "{}", key_fn(&items[row]));
      if key != *known {
        return None;
      }
      replaced.push(row);
    }
    Some(replaced)
  }

  /// Takes the rows `replaced` in their places, and those of `items` after the ones the list has.
  fn replace_and_append<K: Display>(&mut self, items: &[T], replaced: &[usize], key_fn: &impl Fn(&T) -> K) {
    for row in replaced {
      // A key whose item changed is another row under the same key: see `rearrange`.
      self.heights[*row] = None;
      if let Some(estimate) = self.estimates.get_mut(*row) {
        *estimate = NOT_ASKED;
      }
    }
    let added = &items[self.order.len()..];
    self.order.extend(added.iter().map(|item| key_fn(item).to_string()));
    self.heights.resize(self.order.len(), None);
    if self.row_estimate.is_some() {
      self.estimates.resize(self.order.len(), NOT_ASKED);
    }
  }

  /// Takes `items` whose rows went, came or moved anywhere.
  fn rearrange<K: Display>(
    &mut self,
    items: &[T],
    key_fn: &impl Fn(&T) -> K,
    scroll_requested: bool,
    scroll_state: &ScrollState,
  ) -> Option<ShownFirst> {
    let keys: Vec<String> = items.iter().map(|item| key_fn(item).to_string()).collect();
    let mut kept_row = None;
    // Where each row was among the rows before.
    let mut was: Vec<Option<usize>> = {
      let old: HashMap<&str, usize> = self
        .order
        .iter()
        .enumerate()
        .map(|(row, key)| (key.as_str(), row))
        .collect();
      keys.iter().map(|key| old.get(key.as_str()).copied()).collect()
    };
    if !self.order.is_empty() && was.iter().all(Option::is_none) {
      // No key survived: a DIFFERENT dataset swapped in under the same
      // list (e.g. switching record categories). There is no position to
      // restore and every retained height is meaningless. The heights go; their average stays as the estimate, so the
      // new rows are windowed where the list opens (its top, or the end a
      // queued scroll asks for) instead of bootstrapped from the top.
      self.heights = vec![None; keys.len()];
      // An offset the list itself queued again, to open the rows before
      // at it, is not a place in these rows: it goes with them. An offset
      // the app queued for them stays.
      if let Some(BootstrapRestore::Offset {
        offset,
        reached: Some(_),
      }) = self.bootstrap_restore
      {
        scroll_state.drop_pending_scroll_y_offset(offset);
      }
      self.bootstrap_restore = None;
      scroll_state.set_scroll(0.0, 0.0);
    } else {
      if !scroll_requested {
        // A row that left the items has no place to keep.
        kept_row = self
          .first_in_view(scroll_state)
          .filter(|kept| was.contains(&Some(kept.row)))
          .map(|kept| ShownFirst {
            rows_moved_above: keys.get(..=kept.row) != Some(&self.order[..=kept.row]),
            ..kept
          });
      }
      // Heights go only with the keys that disappeared. Keys that survive an
      // item change keep their old measurement as a stale-but-usable
      // estimate: rendered rows re-measure on the very next layout, and
      // dropping every height at once would collapse the prefix to the
      // bootstrap window — teleporting the scroll (clamped against the
      // collapsed content) and blanking the viewport when the same-shaped
      // list is swapped in place (e.g. a preview re-decoded into a new
      // allocation while scrolled deep). A key whose item changed is another
      // row under the same key (another document's line 12): its height
      // goes too, so it counts as the estimate until it is measured, not
      // as the height of the row it replaced.
      for (was, item) in was.iter_mut().zip(items) {
        *was = was.filter(|&old| self.items_snapshot.get(old) == Some(item));
      }
      self.heights = was.iter().map(|was| was.and_then(|old| self.heights[old])).collect();
    }
    if self.row_estimate.is_some() {
      self.estimates = was
        .iter()
        .map(|was| was.map_or(NOT_ASKED, |old| self.estimates[old]))
        .collect();
    }
    self.order = keys;
    kept_row
  }

  /// The first (partially) visible row, with its top, before the rows change. It stays where it is: the offset
  /// follows its top once the prefix is rebuilt. Where that is comes from the estimate of the rows above it that were
  /// never measured, before the change and after it, so none of them is mounted for it, and as they are measured the
  /// offset goes on following it (`keep_shown_first`).
  fn first_in_view(&self, scroll_state: &ScrollState) -> Option<ShownFirst> {
    let last = self.order.len().checked_sub(1)?;
    let scroll_y = scroll_state.kept_scroll_y();
    let row = self.prefix[1..self.order.len() + 1]
      .partition_point(|&bottom| bottom <= scroll_y)
      .min(last);
    Some(ShownFirst {
      key: self.order[row].clone(),
      row,
      top: self.prefix[row],
      scroll_y_requests: scroll_state.scroll_y_requests(),
      rows_moved_above: false,
    })
  }
}

impl<T> VirtualizedRuntime<T> {
  /// Takes the app's estimate as this render gave it. What one gave before for the same items stands.
  pub(super) fn set_row_estimate(&mut self, estimate: Option<RowEstimate<T>>) {
    if estimate.is_some() != self.row_estimate.is_some() {
      self.estimates = match estimate {
        Some(_) => vec![NOT_ASKED; self.order.len()],
        None => Vec::new(),
      };
      self.prefix_dirty_from(0);
    }
    self.row_estimate = estimate;
  }

  /// Has the tops of the rows after `row` summed up again before they are next read.
  pub(super) fn prefix_dirty_from(&mut self, row: usize) {
    self.prefix_dirty = Some(self.prefix_dirty.map_or(row, |dirty| dirty.min(row)));
  }

  /// Cumulative heights (`prefix[i]` = top of row `i`), rebuilt only when
  /// items or measured heights changed, and from the first row that did. Rows that were never measured count
  /// as the app's estimate of them, which is asked for here the first time, or
  /// as the average measured height — off-screen rows are never mounted just
  /// to size them; the extent refines as real heights come in. Row offsets
  /// and the visible range then cost O(1)/O(log n) per scroll tick.
  pub(super) fn rebuild_prefix_if_dirty(&mut self) {
    let Some(mut from) = self.prefix_dirty.take() else {
      return;
    };
    let mut measured_sum = 0.0f64;
    let mut measured_count = 0usize;
    for height in self.heights.iter().flatten() {
      measured_sum += f64::from(*height);
      measured_count += 1;
    }
    if measured_count > 0 {
      // Rows measured at no height (collapsed, not yet laid out) give no
      // estimate: a window sized from a zero estimate holds no row and so
      // never measures one.
      let average = (measured_sum / measured_count as f64) as f32;
      let estimate = (average > 0.0).then_some(average);
      if self.row_estimate.is_none() && estimate != self.estimate {
        // Every row not measured is as high as the average, the ones above too.
        let unmeasured = self.heights.iter().position(Option::is_none);
        from = from.min(unmeasured.unwrap_or(from));
      }
      self.estimate = estimate;
    }
    let estimate = self.estimate.unwrap_or(0.0);
    self.prefix.truncate(from + 1);
    self.prefix.reserve(self.heights.len() - from);
    let mut sum = self.prefix[from];
    let Some(row_estimate) = &self.row_estimate else {
      for height in &self.heights[from..] {
        sum += height.unwrap_or(estimate);
        self.prefix.push(sum);
      }
      return;
    };
    let rows = self.heights[from..]
      .iter()
      .zip(&mut self.estimates[from..])
      .zip(&self.items_snapshot[from..]);
    for ((height, estimate), item) in rows {
      sum += height.unwrap_or_else(|| {
        if estimate.is_nan() {
          *estimate = row_estimate(item);
        }
        *estimate
      });
      self.prefix.push(sum);
    }
  }
}

#[cfg(test)]
mod tests {
  use std::{
    cell::Cell,
    collections::HashSet,
    sync::{
      Mutex,
      atomic::{AtomicUsize, Ordering},
    },
  };

  use super::*;

  /// A row: its key, and what else it says.
  type Item = (u32, u32);

  /// What the list knows of its rows, by the rule and with no short way: a row keeps its height where its key and its
  /// item stay, one not measured is as high as the average, or as its estimate, and each top is the sum of the heights
  /// above it.
  #[derive(Default)]
  struct Model {
    items: Vec<Item>,
    heights: Vec<Option<f32>>,
    average: f32,
    estimated: bool,
  }

  impl Model {
    fn change(&mut self, items: &[Item]) {
      let heights = items
        .iter()
        .map(|item| {
          let old = self.items.iter().position(|old| old == item)?;
          self.heights[old]
        })
        .collect();
      self.heights = heights;
      self.items = items.to_vec();
    }

    fn tops(&mut self) -> Vec<f32> {
      let measured: Vec<f64> = self.heights.iter().flatten().map(|height| f64::from(*height)).collect();
      if !measured.is_empty() {
        self.average = (measured.iter().sum::<f64>() / measured.len() as f64) as f32;
      }
      let mut top = 0.0f32;
      let mut tops = vec![0.0];
      for (height, item) in self.heights.iter().zip(&self.items) {
        top += height.unwrap_or_else(|| {
          if self.estimated {
            estimate_of(item)
          } else {
            self.average
          }
        });
        tops.push(top);
      }
      tops
    }
  }

  fn estimate_of(item: &Item) -> f32 {
    12.0 + ((item.0 * 7 + item.1 * 13) % 31) as f32 * 0.7
  }

  fn change(list: &mut VirtualizedRuntime<Item>, items: Vec<Item>, keys_made: &Cell<usize>) {
    let items = Arc::new(items);
    if let Some(first) = list.first_changed_row(&items) {
      let key_fn = |item: &Item| {
        keys_made.set(keys_made.get() + 1);
        item.0
      };
      list.change_items(&items, first, &key_fn, false, &ScrollState::new());
    }
    list.rebuild_prefix_if_dirty();
  }

  fn measure(list: &mut VirtualizedRuntime<Item>, row: usize, height: f32) {
    list.heights[row] = Some(height);
    list.prefix_dirty_from(row);
    list.rebuild_prefix_if_dirty();
  }

  #[test]
  fn whatever_changes_the_rows_stand_where_their_heights_put_them() {
    whatever_changes(false);
  }

  #[test]
  fn whatever_changes_estimated_rows_stand_as_in_a_list_made_anew_and_each_item_is_asked_for_once() {
    whatever_changes(true);
  }

  fn whatever_changes(estimated: bool) {
    let mut seed = 7u64;
    let mut random = move |below: usize| {
      seed = seed
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
      (seed >> 33) as usize % below.max(1)
    };
    let mut list = VirtualizedRuntime::<Item>::default();
    if estimated {
      let asked = Mutex::new(HashSet::new());
      list.set_row_estimate(Some(Arc::new(move |item| {
        assert!(asked.lock().unwrap().insert(*item), "{item:?} was asked for before");
        estimate_of(item)
      })));
    }
    let mut model = Model {
      estimated,
      ..Model::default()
    };
    let mut next_key = 0;
    let mut new_item = || {
      next_key += 1;
      (next_key, 0)
    };
    let mut items: Vec<Item> = (0..12).map(|_| new_item()).collect();
    for step in 0..4_000 {
      match random(8) {
        // Rows replaced under their keys, one or several.
        0 | 1 => {
          for _ in 0..=random(3) {
            let row = random(items.len());
            if let Some(item) = items.get_mut(row) {
              item.1 += 1;
            }
          }
        }
        // Rows added at the end, with one replaced or none.
        2 | 3 => {
          if random(2) == 0
            && let Some(item) = items.last_mut()
          {
            item.1 += 1;
          }
          for _ in 0..=random(2) {
            items.push(new_item());
          }
        }
        4 => items.insert(random(items.len() + 1), new_item()),
        5 if items.len() > 4 => {
          items.remove(random(items.len()));
        }
        6 if items.len() > 1 => {
          let (one, other) = (random(items.len()), random(items.len()));
          items.swap(one, other);
        }
        // Another data set.
        7 if random(20) == 0 => items = (0..12).map(|_| new_item()).collect(),
        _ => {
          if !items.is_empty() && list.order.len() == items.len() {
            let (row, height) = (random(items.len()), 10.0 + random(60) as f32 * 0.7);
            measure(&mut list, row, height);
            model.heights[row] = Some(height);
          }
        }
      }
      if items.len() > 40 {
        items.truncate(20);
      }
      change(&mut list, items.clone(), &Cell::new(0));
      model.change(&items);
      let keys: Vec<String> = items.iter().map(|item| item.0.to_string()).collect();
      assert_eq!(list.order, keys, "step {step}");
      assert_eq!(list.heights, model.heights, "step {step}");
      assert_eq!(list.prefix, model.tops(), "step {step}");
      if estimated {
        let mut anew = VirtualizedRuntime::<Item>::default();
        anew.set_row_estimate(Some(Arc::new(estimate_of)));
        change(&mut anew, items.clone(), &Cell::new(0));
        anew.heights.clone_from(&list.heights);
        anew.prefix_dirty_from(0);
        anew.rebuild_prefix_if_dirty();
        assert_eq!(list.prefix, anew.prefix, "step {step}");
      }
    }
  }

  #[test]
  fn a_row_replaced_or_added_at_the_end_makes_no_key_for_the_others() {
    let mut list = VirtualizedRuntime::<Item>::default();
    let keys_made = Cell::new(0);
    let mut items: Vec<Item> = (0..1_000).map(|key| (key, 0)).collect();
    change(&mut list, items.clone(), &keys_made);
    assert_eq!(keys_made.replace(0), 1_000);

    items[999].1 = 1;
    change(&mut list, items.clone(), &keys_made);
    assert_eq!(keys_made.replace(0), 1, "the last row was written on");

    items.push((1_000, 0));
    items.push((1_001, 0));
    change(&mut list, items.clone(), &keys_made);
    assert_eq!(keys_made.replace(0), 2, "two rows came at the end");

    // The same items in a list made anew.
    change(&mut list, items.clone(), &keys_made);
    assert_eq!(keys_made.replace(0), 0);
  }

  /// An estimate of `height` for every row, which counts in `asked` how often it is asked for.
  fn counted(asked: &Arc<AtomicUsize>, height: f32) -> Option<RowEstimate<Item>> {
    let asked = asked.clone();
    Some(Arc::new(move |_| {
      asked.fetch_add(1, Ordering::Relaxed);
      height
    }))
  }

  #[test]
  fn an_apps_estimate_is_asked_for_new_and_replaced_rows_alone() {
    let asked = Arc::new(AtomicUsize::new(0));
    let mut list = VirtualizedRuntime::<Item>::default();
    list.set_row_estimate(counted(&asked, 20.0));
    let mut items: Vec<Item> = (0..1_000).map(|key| (key, 0)).collect();
    let mut asked_for = |items: &[Item], estimate: f32| {
      // A render gives its closure anew each time.
      list.set_row_estimate(counted(&asked, estimate));
      change(&mut list, items.to_vec(), &Cell::new(0));
      (asked.swap(0, Ordering::Relaxed), list.prefix[items.len()])
    };
    assert_eq!(asked_for(&items, 20.0), (1_000, 20_000.0));

    // What the closure holds is another now: that is seen for the rows asked for, and for no other.
    items[999].1 = 1;
    assert_eq!(asked_for(&items, 30.0), (1, 20_010.0), "the last row was written on");
    items.push((1_000, 0));
    items.push((1_001, 0));
    assert_eq!(asked_for(&items, 30.0), (2, 20_070.0), "two rows came at the end");
    items.insert(0, (1_002, 0));
    assert_eq!(asked_for(&items, 30.0), (1, 20_100.0), "one came at the top");
    items.remove(500);
    items.swap(3, 700);
    assert_eq!(
      asked_for(&items, 30.0),
      (0, 20_080.0),
      "one went, and two changed places"
    );
    assert_eq!(
      asked_for(&items, 30.0),
      (0, 20_080.0),
      "the same items in a list made anew"
    );
    items.swap(3, 700);
    items[3].1 = 1;
    assert_eq!(asked_for(&items, 30.0), (1, 20_090.0), "one was replaced as it moved");
    let others: Vec<Item> = (5_000..5_010).map(|key| (key, 0)).collect();
    assert_eq!(asked_for(&others, 30.0), (10, 300.0), "another data set");
  }

  #[test]
  fn a_measured_height_that_changes_asks_for_no_estimate() {
    let asked = Arc::new(AtomicUsize::new(0));
    let mut list = VirtualizedRuntime::<Item>::default();
    list.set_row_estimate(counted(&asked, 20.0));
    change(&mut list, (0..1_000).map(|key| (key, 0)).collect(), &Cell::new(0));
    assert_eq!(asked.swap(0, Ordering::Relaxed), 1_000);
    for height in [20.0, 24.0, 60.0] {
      measure(&mut list, 2, height);
      assert_eq!(asked.load(Ordering::Relaxed), 0);
      assert_eq!(list.prefix[1_000], 999.0 * 20.0 + height);
    }
  }

  #[test]
  fn an_estimate_turned_on_or_off_starts_anew() {
    let asked = Arc::new(AtomicUsize::new(0));
    let mut list = VirtualizedRuntime::<Item>::default();
    change(&mut list, (0..4).map(|key| (key, 0)).collect(), &Cell::new(0));
    measure(&mut list, 0, 10.0);
    assert_eq!(list.prefix, [0.0, 10.0, 20.0, 30.0, 40.0]);
    assert!(list.estimates.is_empty());
    for height in [20.0, 30.0] {
      list.set_row_estimate(counted(&asked, height));
      list.rebuild_prefix_if_dirty();
      assert_eq!(asked.swap(0, Ordering::Relaxed), 3, "the rows not measured");
      assert_eq!(list.prefix[4], 10.0 + 3.0 * height);
      list.set_row_estimate(None);
      list.rebuild_prefix_if_dirty();
      assert_eq!(list.prefix, [0.0, 10.0, 20.0, 30.0, 40.0]);
      assert!(list.estimates.is_empty());
    }
  }
}

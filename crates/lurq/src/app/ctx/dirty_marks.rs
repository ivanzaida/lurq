//! What tells the next pass which components to render: each component's own mark, and the way down to those marked
//! below it. A signal is written on any thread, so a mark is made while a pass takes others back.

use std::sync::{
  Arc,
  atomic::{AtomicBool, Ordering},
};

use parking_lot::Mutex;

/// The marks of one component. They change together, under the lock of `child_slots`: a pass that takes them back
/// ([`Self::settle`]) never finds one half of a mark another thread is making. The flags are read without it.
pub(super) struct DirtyMarks {
  /// The component renders in the next pass.
  dirty: AtomicBool,
  /// It does, or a component below it.
  subtree: AtomicBool,
  /// The slots of the children the marked components are in or are.
  child_slots: Mutex<Vec<u64>>,
}

impl DirtyMarks {
  /// The marks of a component that has not rendered yet.
  pub(super) fn unrendered() -> Self {
    Self {
      dirty: AtomicBool::new(true),
      subtree: AtomicBool::new(true),
      child_slots: Mutex::default(),
    }
  }

  pub(super) fn is_dirty(&self) -> bool {
    self.dirty.load(Ordering::Relaxed)
  }

  pub(super) fn any_dirty(&self) -> bool {
    self.subtree.load(Ordering::Relaxed)
  }

  /// Marks the component itself. Returns whether it was not marked.
  fn mark(&self) -> bool {
    let _slots = self.child_slots.lock();
    let was_dirty = self.dirty.swap(true, Ordering::Relaxed);
    !(self.subtree.swap(true, Ordering::Relaxed) && was_dirty)
  }

  /// Marks the way down through the child in `slot`. Returns whether it was not marked.
  pub(super) fn mark_child(&self, slot: u64) -> bool {
    let mut slots = self.child_slots.lock();
    let is_new = !slots.contains(&slot);
    if is_new {
      slots.push(slot);
    }
    !self.subtree.swap(true, Ordering::Relaxed) || is_new
  }

  /// The marked children, for a pass to go through; [`Self::settle`] ends it.
  pub(super) fn take_child_slots(&self) -> Vec<u64> {
    std::mem::take(&mut *self.child_slots.lock())
  }

  /// Takes the mark of the subtree back unless something in it is marked, still or anew.
  pub(super) fn settle(&self) {
    let slots = self.child_slots.lock();
    let any = self.is_dirty() || !slots.is_empty();
    self.subtree.store(any, Ordering::Relaxed);
  }

  pub(super) fn clear(&self) {
    let mut slots = self.child_slots.lock();
    slots.clear();
    self.dirty.store(false, Ordering::Relaxed);
    self.subtree.store(false, Ordering::Relaxed);
  }

  /// What a detailed recording knows the component by.
  #[cfg(feature = "perf_profile")]
  pub(super) fn key(&self) -> usize {
    std::ptr::from_ref(self) as usize
  }
}

#[derive(Clone)]
pub(super) struct DirtyAncestor {
  pub(super) marks: Arc<DirtyMarks>,
  pub(super) child_slot_id: u64,
}

/// A component to mark, with those above it from the root down, each with the slot the way down goes through.
#[derive(Clone)]
pub(super) struct DirtyTarget {
  pub(super) marks: Arc<DirtyMarks>,
  pub(super) ancestors: Arc<[DirtyAncestor]>,
}

impl DirtyTarget {
  /// Marks the component dirty and the way down to it. Returns whether any of it was not marked.
  ///
  /// From the component up: a pass goes down by the marks, and one that found a way down to a child not marked yet
  /// would forget it.
  pub(super) fn mark(&self) -> bool {
    let mut newly = self.marks.mark();
    for ancestor in self.ancestors.iter().rev() {
      newly |= ancestor.marks.mark_child(ancestor.child_slot_id);
    }
    newly
  }
}

#[cfg(test)]
mod tests {
  use std::{
    sync::{Arc, mpsc},
    thread,
    time::Duration,
  };

  use super::{DirtyAncestor, DirtyMarks, DirtyTarget};

  /// A component in the slot 7 of its parent, which is in the slot 3 of the root: none marked.
  fn child_parent_and_root() -> (DirtyTarget, Arc<DirtyMarks>, Arc<DirtyMarks>) {
    let [child, parent, root] = std::array::from_fn(|_| {
      let marks = DirtyMarks::unrendered();
      marks.clear();
      Arc::new(marks)
    });
    let above = |marks: &Arc<DirtyMarks>, child_slot_id| DirtyAncestor {
      marks: marks.clone(),
      child_slot_id,
    };
    let child = DirtyTarget {
      marks: child,
      ancestors: Arc::new([above(&root, 3), above(&parent, 7)]),
    };
    (child, parent, root)
  }

  /// Marks `target` on another thread while `held` is locked, and tells what `seen` gives meanwhile.
  fn while_marking<T>(target: &DirtyTarget, held: &DirtyMarks, seen: impl FnOnce() -> T) -> T {
    let slots = held.child_slots.lock();
    let (began, begins) = mpsc::channel();
    let marker = thread::spawn({
      let target = target.clone();
      move || {
        began.send(()).unwrap();
        target.mark();
      }
    });
    begins.recv().unwrap();
    // Long enough for the marker to stand at the lock.
    thread::sleep(Duration::from_millis(50));
    let seen = seen();
    drop(slots);
    marker.join().unwrap();
    seen
  }

  #[test]
  fn a_parent_is_marked_with_the_way_down_or_not_at_all() {
    let (child, parent, _) = child_parent_and_root();
    let half_marked = while_marking(&child, &parent, || parent.any_dirty());
    assert!(!half_marked, "a pass that settles here would take the mark back");
    assert!(parent.any_dirty());
    assert_eq!(parent.take_child_slots(), [7]);
  }

  #[test]
  fn the_way_down_is_marked_from_its_end() {
    let (child, parent, root) = child_parent_and_root();
    let root_marked = while_marking(&child, &parent, || root.any_dirty());
    assert!(
      !root_marked,
      "a pass that goes down here would find the parent clean and forget it"
    );
    assert_eq!(root.take_child_slots(), [3]);
  }

  #[test]
  fn a_component_is_marked_whole_or_not_at_all() {
    let (child, ..) = child_parent_and_root();
    let half_marked = while_marking(&child, &child.marks, || {
      child.marks.is_dirty() || child.marks.any_dirty()
    });
    assert!(!half_marked);
    assert!(child.marks.is_dirty() && child.marks.any_dirty());
  }

  #[test]
  fn a_mark_made_while_a_pass_goes_through_the_children_stays_for_the_next() {
    let (child, parent, _) = child_parent_and_root();
    assert!(child.mark());
    assert!(!child.mark(), "it is marked already");
    assert_eq!(parent.take_child_slots(), [7]);
    assert!(child.mark(), "the pass took the way down to it: another has to come");
    parent.settle();
    assert!(parent.any_dirty());
    assert_eq!(parent.take_child_slots(), [7]);
    parent.settle();
    assert!(!parent.any_dirty());
  }
}

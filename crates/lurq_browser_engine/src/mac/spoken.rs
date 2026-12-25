//! A page among what reads the screen to a person finds in the window that shows it.
//!
//! WebKit tells a page by its view, which is in the page's `Stage`. The app's view says that it is within it, and it
//! says the same.

use std::{
  mem::ManuallyDrop,
  sync::atomic::{AtomicIsize, Ordering},
};

use dispatch2::DispatchQueue;
use objc2::{MainThreadMarker, rc::Retained};
use objc2_app_kit::{NSAccessibility, NSView};
use objc2_foundation::NSArray;

use super::{Host, view::View};
use crate::Page;

/// The view a page is shown in, by its number, for as long as an `InWindow` holds it.
#[derive(Default)]
pub(crate) struct Spoken(AtomicIsize);

impl Spoken {
  fn within(&self) -> Option<Retained<NSView>> {
    MainThreadMarker::new()?;
    // SAFETY: it is held for as long as the number is here, which changes on this thread alone.
    unsafe { Retained::retain(self.0.load(Ordering::Relaxed) as *mut NSView) }
  }

  /// The page has a view now.
  pub(super) fn joins(&self, page: &Retained<View>) {
    if let Some(within) = self.within() {
      page.is_told_in(Some(&within));
      changes(&within, page, true);
    }
  }

  pub(super) fn parts(&self, page: &Retained<View>) {
    page.is_told_in(None);
    if let Some(within) = self.within() {
      changes(&within, page, false);
    }
  }
}

fn changes(within: &NSView, page: &Retained<View>, is_there: bool) {
  let mut parts = within
    .accessibilityChildren()
    .map_or_else(Vec::new, |parts| parts.to_vec());
  parts.retain(|part| !std::ptr::addr_eq(Retained::as_ptr(part), Retained::as_ptr(page)));
  if is_there {
    parts.push(page.clone().into());
  }
  // SAFETY: each part is told of by AppKit's own protocol.
  unsafe { within.setAccessibilityChildren(Some(&NSArray::from_retained_slice(&parts))) };
}

/// A page stands in a view of the app's for what reads the screen to a person: it is found there for as long as this
/// lives.
pub struct InWindow {
  page: Page,
  view: ManuallyDrop<Retained<NSView>>,
}

// SAFETY: the view is asked, and let go of, on the main thread alone.
unsafe impl Send for InWindow {}
// SAFETY: as above, and nothing is told by what is shared.
unsafe impl Sync for InWindow {}

impl InWindow {
  /// `view` is the number of the `NSView` that shows the page. Called on the main thread, else it gives `None`.
  pub fn new(page: &Page, view: isize) -> Option<Self> {
    MainThreadMarker::new()?;
    // SAFETY: the app gives a view that lives.
    let held = unsafe { Retained::retain(view as *mut NSView) }?;
    parts(page);
    page.0.spoken.0.store(view, Ordering::Relaxed);
    if let Some(hosted) = Host::page(page.0.id) {
      page.0.spoken.joins(&hosted.view);
    }
    Some(Self {
      page: page.clone(),
      view: ManuallyDrop::new(held),
    })
  }
}

fn parts(page: &Page) {
  if let Some(hosted) = Host::page(page.0.id) {
    page.0.spoken.parts(&hosted.view);
  }
}

impl Drop for InWindow {
  fn drop(&mut self) {
    let own = Retained::as_ptr(&self.view) as isize;
    let page = self.page.clone();
    let left = move || {
      // Another took the page since.
      if page.0.spoken.0.load(Ordering::Relaxed) == own {
        parts(&page);
        page.0.spoken.0.store(0, Ordering::Relaxed);
      }
      // SAFETY: it was held by this alone, which is no more.
      drop(unsafe { Retained::from_raw(own as *mut NSView) });
    };
    match MainThreadMarker::new() {
      Some(_) => left(),
      None => DispatchQueue::main().exec_async(left),
    }
  }
}

//! A dialog over the page and no more: the rest of the window goes on.

use std::sync::{
  Arc,
  atomic::{AtomicBool, Ordering},
};

use lurq::{
  app::{ctx::Ctx, events::MouseEvent, theme::PaletteColor},
  components::Column,
  layout::{Alignment, layout_kind::Justify},
  node::{Element, dimension::Dimension},
};

use super::Place;

/// Between the dialog and the page's edges.
const MARGIN: f32 = 16.0;

/// Who had the keys while the dialog was open, for the page to have them again after it.
pub(super) struct Keys {
  place: Place,
  is_in: Arc<AtomicBool>,
  is_over: Arc<dyn Fn() -> bool + Send + Sync>,
}

impl Keys {
  /// `is_over` says whether the dialog is answered, or was let go of.
  pub fn new(ctx: &Ctx, place: &Place, is_over: impl Fn() -> bool + Send + Sync + 'static) -> Self {
    // Only from the page: a person may be writing elsewhere.
    if place.has_focus() {
      ctx.focus_visible(&place.asks);
    }
    Self {
      place: place.clone(),
      is_in: Arc::default(),
      is_over: Arc::new(is_over),
    }
  }

  /// `dialog` is drawn in place (`inline`). `escape` is what Escape does while the focus is in it.
  pub fn over(&self, dialog: impl Into<Element>, escape: Option<Arc<dyn Fn() + Send + Sync>>) -> Element {
    let full = Dimension::Pct(100.0);
    let (came, went, is_over, back) = (
      Arc::clone(&self.is_in),
      Arc::clone(&self.is_in),
      Arc::clone(&self.is_over),
      self.place.clone(),
    );
    let pressed = self.place.clone();
    let over = Column::new()
      .absolute(0.0, 0.0, full, full)
      .align_items(Alignment::Center)
      .justify(Justify::Center)
      .padding(MARGIN)
      .clip()
      .background(PaletteColor::Scrim)
      .ref_element(self.place.asks.clone())
      .on_focus(move || came.store(true, Ordering::Relaxed))
      .on_blur(move || {
        // It went with the dialog, and not elsewhere.
        if went.swap(false, Ordering::Relaxed) && is_over() {
          back.focus.focus(&back.anchor);
        }
      })
      // A press beside the dialog is in the page, whose keys are the dialog's.
      .on_click(move |_: MouseEvent| pressed.focus.focus_visible(&pressed.asks))
      .on_key_down(move |event: lurq::app::events::KeyboardEvent| {
        if let Some(escape) = &escape
          && event.focus_within
          && event.key == "Escape"
          && !event.composing
        {
          event.prevent_default();
          escape();
        }
      })
      .child(dialog);
    self.place.is_of_the_page(over).into()
  }
}

impl Drop for Keys {
  fn drop(&mut self) {
    if self.is_in.swap(false, Ordering::Relaxed) {
      self.place.focus.focus(&self.place.anchor);
    }
  }
}

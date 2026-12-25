//! What a page's view is in. It draws the page twice: as it is, and once more on the one point of its window that is
//! on a screen, almost clear.
//!
//! The system draws a screen anew for what changes on that screen, and gives a capture its frames then. So a change
//! that is not on that point would be seen once something else moves.

use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, rc::Retained};
use objc2_app_kit::{NSAutoresizingMaskOptions, NSResponder, NSView};
use objc2_foundation::NSPoint;
use objc2_quartz_core::{CALayer, CAReplicatorLayer, CATransform3D};

/// The least a screen shows. One that is wholly clear is not drawn.
const CLEAR: f32 = 1.0 / 255.0;

define_class!(
  // SAFETY: a view may be subclassed, and it is let go of on the main thread.
  #[unsafe(super(NSView, NSResponder))]
  #[thread_kind = MainThreadOnly]
  pub(super) struct Twice;

  impl Twice {
    #[unsafe(method_id(makeBackingLayer))]
    fn backing(&self) -> Retained<CALayer> {
      let layer = CAReplicatorLayer::new();
      layer.setInstanceCount(2);
      layer.setInstanceAlphaOffset(CLEAR - 1.0);
      Retained::into_super(layer)
    }
  }
);

impl Twice {
  pub(super) fn new(mtm: MainThreadMarker) -> Retained<Self> {
    let this = Self::alloc(mtm).set_ivars(());
    // SAFETY: the view's own initializer.
    let twice: Retained<Self> = unsafe { msg_send![super(this), init] };
    twice.setWantsLayer(true);
    twice
  }

  pub(super) fn has(&self, view: Option<&NSView>) {
    for old in &self.subviews() {
      old.removeFromSuperview();
    }
    if let Some(view) = view {
      view.setFrame(self.bounds());
      view.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
      );
      self.addSubview(view);
    }
  }

  fn replicator(&self) -> Option<Retained<CAReplicatorLayer>> {
    self.layer()?.downcast().ok()
  }

  /// By as little as can be: one is as clear as the other to the eye.
  pub(super) fn changes(&self) {
    if let Some(layer) = self.replicator() {
      let was = layer.instanceAlphaOffset();
      layer.setInstanceAlphaOffset(if was == CLEAR - 1.0 { CLEAR * 1.5 } else { CLEAR } - 1.0);
    }
  }

  /// The point of it that is on a screen, by its lower left corner.
  pub(super) fn is_on_a_screen_at(&self, at: NSPoint) {
    let Some(layer) = self.replicator() else { return };
    let (size, anchor) = (self.bounds().size, layer.anchorPoint());
    let (across, up) = (1.0 / size.width.max(1.0), 1.0 / size.height.max(1.0));
    // It is made smaller about the anchor.
    let moved = CATransform3D::new_translation(
      at.x - anchor.x * size.width * (1.0 - across),
      at.y - anchor.y * size.height * (1.0 - up),
      0.0,
    );
    layer.setInstanceTransform(moved.scale(across, up, 1.0));
  }
}

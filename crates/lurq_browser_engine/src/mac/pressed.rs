//! The buttons of the pointer a page is told are held.
//!
//! WebKit asks AppKit which are, whatever event it is given. That is what the person does: for an agent's press there
//! is none, and a quick one is over before the page hears of it. So AppKit's answer has those of the page's pointer
//! too, from the first press that it does not know of.

use std::sync::{
  OnceLock,
  atomic::{AtomicUsize, Ordering},
};

use objc2::{
  ClassType,
  runtime::{AnyClass, Imp, Sel},
  sel,
};
use objc2_app_kit::NSEvent;

use crate::Button;

type Asked = unsafe extern "C-unwind" fn(&AnyClass, Sel) -> usize;

static HELD: AtomicUsize = AtomicUsize::new(0);
static SYSTEMS: OnceLock<Asked> = OnceLock::new();

unsafe extern "C-unwind" fn asked(class: &AnyClass, name: Sel) -> usize {
  // SAFETY: the system's own method, called as it is.
  let own = SYSTEMS.get().map_or(0, |own| unsafe { own(class, name) });
  own | HELD.load(Ordering::Relaxed)
}

pub(super) fn holds(button: Option<Button>) {
  let held = button.map_or(0, |button| match button {
    Button::Left => 1,
    Button::Right => 2,
    Button::Middle => 4,
  });
  HELD.store(held, Ordering::Relaxed);
  if SYSTEMS.get().is_some() || NSEvent::pressedMouseButtons() & held == held {
    return;
  }
  let Some(method) = NSEvent::class().class_method(sel!(pressedMouseButtons)) else {
    return;
  };
  // SAFETY: a method that takes nothing and gives an `NSUInteger` is replaced by one of the same kind, on the main
  // thread, and the one before is known by then.
  unsafe {
    let _ = SYSTEMS.set(std::mem::transmute::<Imp, Asked>(method.implementation()));
    let ours = std::mem::transmute::<Asked, Imp>(asked);
    method.set_implementation(ours);
  }
}

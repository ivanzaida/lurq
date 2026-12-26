//! The pointer, a finger, a pen, text that is written, and what is dragged.

use std::{
  cell::{Cell, RefCell},
  rc::Rc,
  time::{Duration, Instant},
};

use objc2::{msg_send, rc::Retained, runtime::ProtocolObject, sel};
use objc2_app_kit::{
  NSDragOperation, NSEvent, NSEventType, NSPasteboard, NSPasteboardNameDrag, NSPasteboardWriting, NSTrackingAreaOptions,
};
use objc2_core_foundation::CGPoint;
use objc2_core_graphics::{CGEvent, CGEventField, CGEventFlags, CGEventType, CGMouseButton, CGScrollEventUnit};
use objc2_foundation::{NSArray, NSNotFound, NSPoint, NSRange, NSString, NSURL};
use serde_json::json;

use super::{
  hosted::Hosted,
  keys::{flags, is_held, now},
  pressed, turns,
  view::Drag,
  world,
};
use crate::{
  Finger,
  input::{Button, Dragged, Input, Modifiers, Mouse},
};

/// What a page does for so long after a press is the person's doing, as Chromium has it.
const PRESSED: Duration = Duration::from_secs(5);
/// Presses so near in time and place are of one double or triple click.
const AGAIN: Duration = Duration::from_millis(500);
const NEAR: i32 = 5;
/// How far a finger moves before it scrolls, in CSS pixels.
const TAPS: f64 = 10.0;
/// A notch of the wheel is 120, and 100 pixels.
const NOTCH: f64 = 100.0 / 120.0;
/// A key that nothing in the page hears is waited for no longer.
const COMES: Duration = Duration::from_millis(100);

type At = (i32, i32);

/// How many were given, and how many the page has heard.
#[derive(Clone, Copy, Default)]
struct Keys {
  given: u32,
  came: u32,
}

#[derive(Default)]
pub(super) struct Hand {
  pressed: Cell<Option<Instant>>,
  /// The last press, and how many there were in a row.
  last: Cell<Option<(Instant, At, isize)>>,
  /// What a drag begun in the page carries.
  dragging: RefCell<Option<Retained<Drag>>>,
  /// What is dragged over the page from outside.
  brought: RefCell<Option<Retained<Drag>>>,
  finger: Cell<Option<(At, bool)>>,
  /// Keys go by the system's input methods, and come to the page after what is given to it straight. So all else that
  /// is not a mere move waits for them.
  keys: Cell<Keys>,
  waits: RefCell<Vec<Input>>,
}

impl Hand {
  pub(super) fn press(&self) {
    self.pressed.set(Some(Instant::now()));
  }

  pub(super) fn is_pressed(&self) -> bool {
    self.pressed.get().is_some_and(|at| at.elapsed() < PRESSED)
  }

  /// Whether some are on their way to the page.
  pub(super) fn has_keys(&self) -> bool {
    let Keys { given, came } = self.keys.get();
    given > came || !self.waits.borrow().is_empty()
  }

  pub(super) fn lets_go(&self) {
    pressed::holds(None);
    self.dragging.take();
    self.brought.take();
    self.finger.take();
    self.waits.take();
    self.keys.take();
  }

  fn clicks(&self, at: At, double: bool) -> isize {
    let near = |was: At| (was.0 - at.0).abs() <= NEAR && (was.1 - at.1).abs() <= NEAR;
    let before = self
      .last
      .get()
      .filter(|(when, was, _)| when.elapsed() < AGAIN && near(*was));
    let clicks = match before {
      Some((.., count)) if double || count > 1 => count + 1,
      _ if double => 2,
      _ => 1,
    };
    self.last.set(Some((Instant::now(), at, clicks)));
    clicks
  }
}

impl Mouse {
  pub(super) fn is_press(self) -> bool {
    matches!(self, Self::Down { .. } | Self::Up { .. })
  }
}

impl Hosted {
  /// Gives back what need not wait.
  pub(super) fn waits_for_keys(self: &Rc<Self>, input: Input) -> Option<Input> {
    let hand = &self.hand;
    let Keys { given, came } = hand.keys.get();
    let is_move = matches!(
      &input,
      Input::Mouse {
        what: Mouse::Move | Mouse::Leave,
        ..
      }
    );
    if !hand.waits.borrow().is_empty() || (given > came && !is_move && !matches!(input, Input::Key(_))) {
      hand.waits.borrow_mut().push(input);
      return None;
    }
    if matches!(&input, Input::Key(key) if key.down && !is_held(key)) {
      let given = given + 1;
      hand.keys.set(Keys { given, came });
      let page = Rc::downgrade(self);
      turns::after(COMES, move || {
        if let Some(page) = page.upgrade() {
          page.keys_came(given);
        }
      });
    }
    Some(input)
  }

  pub(super) fn key_came(self: &Rc<Self>) {
    self.keys_came(self.hand.keys.get().came + 1);
  }

  /// So many of them, at least.
  fn keys_came(self: &Rc<Self>, count: u32) {
    let Keys { given, came } = self.hand.keys.get();
    let came = came.max(count).min(given);
    self.hand.keys.set(Keys { given, came });
    if came == given {
      for input in self.hand.waits.take() {
        self.input(input);
      }
    }
  }

  /// From physical pixels of the page to points of the window, which are counted from below.
  fn point(&self, (x, y): At) -> NSPoint {
    let points = self.points.get();
    NSPoint::new(
      (f64::from(x) + 0.5) / points,
      self.view.frame().size.height - (f64::from(y) + 0.5) / points,
    )
  }

  fn mouse_event(&self, kind: NSEventType, at: At, modifiers: Modifiers, clicks: isize) -> Option<Retained<NSEvent>> {
    if [
      NSEventType::OtherMouseDown,
      NSEventType::OtherMouseDragged,
      NSEventType::OtherMouseUp,
    ]
    .contains(&kind)
    {
      // AppKit has no word for which button it is. The two count the kinds alike.
      let event = CGEvent::new_mouse_event(None, CGEventType(kind.0 as u32), CGPoint::ZERO, CGMouseButton::Center)?;
      CGEvent::set_integer_value_field(Some(&event), CGEventField::MouseEventClickState, clicks as i64);
      CGEvent::set_flags(Some(&event), CGEventFlags(flags(modifiers).0 as u64));
      return self.of_the_screen(&event, at);
    }
    NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
      kind,
      self.point(at),
      flags(modifiers),
      now(),
      self.plan.stage().windowNumber(),
      None,
      0,
      clicks,
      1.0,
    )
  }

  /// An event of no window is told where it is on the screen, and the view takes that for its place in the window.
  fn of_the_screen(&self, event: &CGEvent, at: At) -> Option<Retained<NSEvent>> {
    let place = self.point(at);
    CGEvent::set_location(
      Some(event),
      CGPoint::new(place.x, super::stage::main_height(super::mtm()) - place.y),
    );
    NSEvent::eventWithCGEvent(event)
  }

  pub(super) fn mouse(self: &Rc<Self>, at: At, held: Option<Button>, modifiers: Modifiers, what: Mouse) {
    if self.drags(at, what) {
      return;
    }
    pressed::holds(match what {
      Mouse::Down { button, .. } => Some(button),
      _ => held,
    });
    let view = &self.view;
    let send = |kind, clicks, does: &dyn Fn(&NSEvent)| {
      if let Some(event) = self.mouse_event(kind, at, modifiers, clicks) {
        does(&event);
      }
    };
    match what {
      Mouse::Move => match held {
        None => send(NSEventType::MouseMoved, 0, &|event| self.hovers(event)),
        Some(Button::Left) => send(NSEventType::LeftMouseDragged, 1, &|event| view.mouseDragged(event)),
        Some(Button::Right) => send(NSEventType::RightMouseDragged, 1, &|event| {
          view.rightMouseDragged(event)
        }),
        Some(Button::Middle) => send(NSEventType::OtherMouseDragged, 1, &|event| {
          view.otherMouseDragged(event)
        }),
      },
      Mouse::Leave => {
        // SAFETY: no data is given with it.
        let event = unsafe {
          NSEvent::enterExitEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_trackingNumber_userData(
          NSEventType::MouseExited,
          self.point((-10, -10)),
          flags(modifiers),
          now(),
          self.plan.stage().windowNumber(),
          None,
          0,
          0,
          std::ptr::null_mut(),
        )
        };
        event.into_iter().for_each(|event| self.hovers(&event));
      }
      Mouse::Down { button, double } => {
        let clicks = self.hand.clicks(at, double);
        match button {
          Button::Left => send(NSEventType::LeftMouseDown, clicks, &|event| view.mouseDown(event)),
          Button::Right => send(NSEventType::RightMouseDown, clicks, &|event| view.rightMouseDown(event)),
          Button::Middle => send(NSEventType::OtherMouseDown, clicks, &|event| view.otherMouseDown(event)),
        }
      }
      Mouse::Up { button } => {
        self.is_pressed();
        let clicks = self.hand.last.get().map_or(1, |(.., clicks)| clicks);
        match button {
          Button::Left => send(NSEventType::LeftMouseUp, clicks, &|event| view.mouseUp(event)),
          Button::Right => send(NSEventType::RightMouseUp, clicks, &|event| view.rightMouseUp(event)),
          Button::Middle => send(NSEventType::OtherMouseUp, clicks, &|event| view.otherMouseUp(event)),
        }
      }
      Mouse::Wheel { x, y } => self.scrolls(at, (f64::from(x) * NOTCH, f64::from(y) * NOTCH)),
    }
  }

  /// The pointer over the page is told to who watches it for the view: the system tells it so.
  fn hovers(&self, event: &NSEvent) {
    let areas = self.view.trackingAreas();
    let areas = areas
      .iter()
      .filter(|area| area.options().contains(NSTrackingAreaOptions::MouseMoved));
    for owner in areas.filter_map(|area| area.owner()) {
      let what = if event.r#type() == NSEventType::MouseMoved {
        sel!(mouseMoved:)
      } else {
        sel!(mouseExited:)
      };
      if owner.class().responds_to(what) {
        // SAFETY: who watches an area is told by these.
        unsafe {
          match what == sel!(mouseMoved:) {
            true => msg_send![&*owner, mouseMoved: event],
            false => msg_send![&*owner, mouseExited: event],
          }
        }
      }
    }
  }

  /// By so many CSS pixels.
  fn scrolls(&self, at: At, (x, y): (f64, f64)) {
    let points = self.scale.get() / self.points.get();
    let side = |side: f64| (side * points).round() as i32;
    let event = CGEvent::new_scroll_wheel_event2(None, CGScrollEventUnit::Pixel, 2, side(y), -side(x), 0);
    if let Some(event) = event.and_then(|event| self.of_the_screen(&event, at)) {
      self.view.scrollWheel(&event);
    }
  }

  /// Text that no key wrote.
  pub(super) fn types(&self, text: &str) {
    let none = NSRange::new(NSNotFound as usize, 0);
    // SAFETY: the view takes text as every view that is written in does.
    unsafe { msg_send![&self.view, insertText: &*NSString::from_str(text), replacementRange: none] }
  }

  /// Text that is not yet what it will be.
  pub(super) fn composes(&self, text: &str) {
    let none = NSRange::new(NSNotFound as usize, 0);
    let text = NSString::from_str(text);
    let end = NSRange::new(text.length(), 0);
    // SAFETY: as above.
    unsafe { msg_send![&self.view, setMarkedText: &*text, selectedRange: end, replacementRange: none] }
  }

  /// macOS has no touch: a finger presses where it is let go of, and scrolls as it moves. A pen is a mouse to WebKit.
  pub(super) fn touch(self: &Rc<Self>, at: At, pen: bool, what: Finger) {
    let none = Modifiers::default();
    let left = Button::Left;
    let (down, up) = (
      Mouse::Down {
        button: left,
        double: false,
      },
      Mouse::Up { button: left },
    );
    if pen {
      return match what {
        Finger::Down => self.mouse(at, None, none, down),
        Finger::Move => self.mouse(at, Some(left), none, Mouse::Move),
        Finger::Up => self.mouse(at, None, none, up),
        // Let go of outside the page, it clicks nothing.
        Finger::Cancel => self.mouse((-10, -10), None, none, up),
      };
    }
    match (what, self.hand.finger.get()) {
      (Finger::Down, _) => self.hand.finger.set(Some((at, false))),
      (Finger::Move, Some((was, scrolls))) => {
        let side = |now: i32, was: i32| f64::from(now - was) / self.scale.get();
        let (x, y) = (side(at.0, was.0), side(at.1, was.1));
        if scrolls || x.abs().max(y.abs()) > TAPS {
          self.scrolls(was, (-x, y));
          self.hand.finger.set(Some((at, true)));
        }
      }
      (Finger::Up, Some((was, false))) => {
        self.hand.finger.take();
        for what in [Mouse::Move, down, up] {
          self.mouse(was, None, none, what);
        }
      }
      _ => drop(self.hand.finger.take()),
    }
  }

  /// Whether a drag that began in the page takes it.
  fn drags(self: &Rc<Self>, at: At, what: Mouse) -> bool {
    let place = self.point(at);
    if self.view.takes_drag() {
      // SAFETY: the name is AppKit's own. The page wrote there what it drags.
      let board = NSPasteboard::pasteboardWithName(unsafe { NSPasteboardNameDrag });
      let drag = Drag::new(
        self.plan.stage().clone().into_super(),
        board,
        Some(self.view.clone()),
        place,
      );
      let _: NSDragOperation = self.asks_drag(&drag, place, "draggingEntered:");
      *self.hand.dragging.borrow_mut() = Some(drag);
    }
    let Some(drag) = self.hand.dragging.borrow().clone() else {
      return false;
    };
    match what {
      Mouse::Move => drop(self.asks_drag(&drag, place, "draggingUpdated:")),
      Mouse::Up { .. } => {
        self.hand.dragging.take();
        self.drops(drag, place, true);
      }
      _ => return false,
    }
    true
  }

  fn asks_drag(&self, drag: &Drag, at: NSPoint, what: &str) -> NSDragOperation {
    let drag = drag.is_at(at);
    // SAFETY: the view is told of a drag as of the system's.
    unsafe {
      match what {
        "draggingEntered:" => msg_send![&self.view, draggingEntered: drag],
        _ => msg_send![&self.view, draggingUpdated: drag],
      }
    }
  }

  /// Once the page said what it would do with it: it is told where the drag is, and answers later.
  fn drops(self: &Rc<Self>, drag: Retained<Drag>, at: NSPoint, is_own: bool) {
    self.asks_drag(&drag, at, "draggingUpdated:");
    let page = Rc::downgrade(self);
    world::ask(&self.view, None, "0", move |_| {
      let Some(page) = page.upgrade() else { return };
      let does = page.asks_drag(&drag, at, "draggingUpdated:");
      let told = drag.is_at(at);
      // SAFETY: as above.
      unsafe {
        if does == NSDragOperation::None {
          let _: () = msg_send![&page.view, draggingExited: told];
        } else {
          let _: bool = msg_send![&page.view, prepareForDragOperation: told];
          let _: bool = msg_send![&page.view, performDragOperation: told];
        }
        if is_own {
          page.ends_drag(at, does);
        }
      }
    });
  }

  fn ends_drag(&self, at: NSPoint, did: NSDragOperation) {
    let there = self.plan.stage().convertPointToScreen(at);
    // SAFETY: the view is told as the source of a drag is.
    unsafe {
      let session: *mut objc2_app_kit::NSDraggingSession = std::ptr::null_mut();
      msg_send![&self.view, draggingSession: session, endedAtPoint: there, operation: did]
    }
  }

  /// What is dragged over the page from outside it.
  pub(super) fn dragged(self: &Rc<Self>, at: At, what: Dragged) {
    let place = self.point(at);
    if let Dragged::Enter(files) = &what {
      let board = NSPasteboard::pasteboardWithUniqueName();
      let files: Vec<_> = files.iter().filter_map(NSURL::from_file_path).collect();
      let files: Vec<&ProtocolObject<dyn NSPasteboardWriting>> =
        files.iter().map(|file| ProtocolObject::from_ref(&**file)).collect();
      board.clearContents();
      board.writeObjects(&NSArray::from_slice(&files));
      let drag = Drag::new(self.plan.stage().clone().into_super(), board, None, place);
      self.asks_drag(&drag, place, "draggingEntered:");
      *self.hand.brought.borrow_mut() = Some(drag);
      return;
    }
    let Some(drag) = self.hand.brought.borrow().clone() else {
      return;
    };
    match what {
      Dragged::Drop => {
        self.hand.brought.take();
        self.drops(drag, place, false);
      }
      Dragged::Leave => {
        self.hand.brought.take();
        // SAFETY: the view is told of a drag as of the system's.
        unsafe { msg_send![&self.view, draggingExited: drag.is_at(place)] }
      }
      _ => drop(self.asks_drag(&drag, place, "draggingUpdated:")),
    }
  }

  /// A command of an editor's, where the page is written in.
  pub(super) fn writes(&self, how: &str) {
    world::ask(
      &self.view,
      None,
      &format!("document.execCommand({})", json!(how)),
      |_| {},
    );
  }
}

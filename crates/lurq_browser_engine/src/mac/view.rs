//! The web view, with what it would have the system do on the person's screen: a drag, a menu.

use std::{
  cell::{Cell, RefCell},
  ptr::NonNull,
};

use block2::DynBlock;
use objc2::{
  DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
  rc::{Retained, Weak},
  runtime::{AnyClass, AnyObject, Bool, NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_app_kit::{
  NSAccessibilityParentAttribute, NSAccessibilityTopLevelUIElementAttribute, NSAccessibilityWindowAttribute,
  NSDragOperation, NSDraggingFormation, NSDraggingInfo, NSDraggingItem, NSDraggingItemEnumerationOptions,
  NSDraggingSession, NSEvent, NSImage, NSMenu, NSPasteboard, NSPasteboardReadingOptionKey, NSResponder,
  NSSpringLoadingHighlight, NSView, NSWindow,
};
use objc2_foundation::{NSArray, NSDictionary, NSPoint, NSRect, NSSize, NSString, NSURL};
use objc2_web_kit::{WKWebView, WKWebViewConfiguration};

#[derive(Default)]
pub(super) struct Shown {
  drags: Cell<bool>,
  /// The app's view that shows the page.
  within: RefCell<Weak<NSView>>,
}

define_class!(
  // SAFETY: a web view may be subclassed, and it is let go of on the main thread.
  #[unsafe(super(WKWebView, NSView, NSResponder))]
  #[thread_kind = MainThreadOnly]
  #[ivars = Shown]
  pub(super) struct View;

  unsafe impl NSObjectProtocol for View {}

  impl View {
    /// The system's own drag would go after the person's cursor, and hold this thread until they let go.
    #[unsafe(method(beginDraggingSessionWithItems:event:source:))]
    fn begins_drag(
      &self,
      _items: &NSArray<NSDraggingItem>,
      _event: &NSEvent,
      _source: &AnyObject,
    ) -> *mut NSDraggingSession {
      self.ivars().drags.set(true);
      std::ptr::null_mut()
    }

    /// The same, as WebKit begins it before macOS 27.
    #[unsafe(method(dragImage:at:offset:event:pasteboard:source:slideBack:))]
    fn begins_drag_of(
      &self,
      _image: Option<&NSImage>,
      _at: NSPoint,
      _offset: NSSize,
      _event: Option<&NSEvent>,
      _board: Option<&NSPasteboard>,
      _source: Option<&AnyObject>,
      _slides_back: bool,
    ) {
      self.ivars().drags.set(true);
    }

    /// `js/own.js` has taken it, but where a page has no scripts of ours.
    #[unsafe(method(willOpenMenu:withEvent:))]
    fn opens_menu(&self, menu: &NSMenu, _event: &NSEvent) {
      menu.removeAllItems();
    }

    #[unsafe(method(accessibilityFrame))]
    fn frame_told(&self) -> NSRect {
      let own = self.convertRect_toView(self.bounds(), None);
      self.window().map_or(own, |stage| stage.convertRectToScreen(own))
    }

    /// WebKit answers for the window it is in, which is not the one a person sees.
    #[unsafe(method_id(accessibilityAttributeValue:))]
    fn told(&self, what: &NSString) -> Option<Retained<AnyObject>> {
      // SAFETY: the names are AppKit's own, and WebKit answers of the rest.
      unsafe {
        let within = self.ivars().within.borrow().load();
        match within {
          Some(within) if what == NSAccessibilityParentAttribute => Some(within.into()),
          Some(within) if what == NSAccessibilityWindowAttribute || what == NSAccessibilityTopLevelUIElementAttribute => {
            within.window().map(Into::into)
          }
          _ => msg_send![super(self), accessibilityAttributeValue: what],
        }
      }
    }
  }
);

impl View {
  pub(super) fn new(mtm: MainThreadMarker, set: &WKWebViewConfiguration) -> Retained<Self> {
    let this = Self::alloc(mtm).set_ivars(Shown::default());
    let frame = NSRect::new(NSPoint::ZERO, NSSize::new(1280.0, 720.0));
    // SAFETY: the web view's own initializer.
    unsafe { msg_send![super(this), initWithFrame: frame, configuration: set] }
  }

  /// Whether a drag began in the page since it was last asked.
  pub(super) fn takes_drag(&self) -> bool {
    self.ivars().drags.replace(false)
  }

  pub(super) fn is_told_in(&self, view: Option<&Retained<NSView>>) {
    *self.ivars().within.borrow_mut() = view.map(Weak::from_retained).unwrap_or_default();
  }
}

pub(super) struct Carried {
  board: Retained<NSPasteboard>,
  /// The view it began in, where it began in one.
  source: Option<Retained<View>>,
  window: Retained<NSWindow>,
  at: Cell<NSPoint>,
  number: isize,
}

define_class!(
  // SAFETY: an object of its own.
  #[unsafe(super(NSObject))]
  #[thread_kind = MainThreadOnly]
  #[ivars = Carried]
  /// A drag, as a view is told of the system's.
  pub(super) struct Drag;

  unsafe impl NSObjectProtocol for Drag {}

  #[allow(deprecated, reason = "a part of the protocol")]
  unsafe impl NSDraggingInfo for Drag {
    #[unsafe(method_id(draggingDestinationWindow))]
    fn window(&self) -> Option<Retained<NSWindow>> {
      Some(self.ivars().window.clone())
    }

    #[unsafe(method(draggingSourceOperationMask))]
    fn may(&self) -> NSDragOperation {
      match self.ivars().source {
        Some(_) => NSDragOperation::Every,
        None => NSDragOperation::Copy,
      }
    }

    #[unsafe(method(draggingLocation))]
    fn at(&self) -> NSPoint {
      self.ivars().at.get()
    }

    #[unsafe(method(draggedImageLocation))]
    fn image_at(&self) -> NSPoint {
      self.ivars().at.get()
    }

    #[unsafe(method_id(draggedImage))]
    fn image(&self) -> Option<Retained<NSImage>> {
      None
    }

    #[unsafe(method_id(draggingPasteboard))]
    fn board(&self) -> Retained<NSPasteboard> {
      self.ivars().board.clone()
    }

    #[unsafe(method_id(draggingSource))]
    fn source(&self) -> Option<Retained<AnyObject>> {
      self.ivars().source.clone().map(Into::into)
    }

    #[unsafe(method(draggingSequenceNumber))]
    fn number(&self) -> isize {
      self.ivars().number
    }

    #[unsafe(method(slideDraggedImageTo:))]
    fn slide(&self, _to: NSPoint) {}

    #[unsafe(method_id(namesOfPromisedFilesDroppedAtDestination:))]
    fn promised(&self, _there: &NSURL) -> Option<Retained<NSArray<NSString>>> {
      None
    }

    #[unsafe(method(draggingFormation))]
    fn formation(&self) -> NSDraggingFormation {
      NSDraggingFormation::None
    }

    #[unsafe(method(setDraggingFormation:))]
    fn set_formation(&self, _formation: NSDraggingFormation) {}

    #[unsafe(method(animatesToDestination))]
    fn animates(&self) -> bool {
      false
    }

    #[unsafe(method(setAnimatesToDestination:))]
    fn set_animates(&self, _animates: bool) {}

    #[unsafe(method(numberOfValidItemsForDrop))]
    fn items(&self) -> isize {
      1
    }

    #[unsafe(method(setNumberOfValidItemsForDrop:))]
    fn set_items(&self, _items: isize) {}

    #[unsafe(method(enumerateDraggingItemsWithOptions:forView:classes:searchOptions:usingBlock:))]
    fn each(
      &self,
      _how: NSDraggingItemEnumerationOptions,
      _of: Option<&NSView>,
      _classes: &NSArray<AnyClass>,
      _what: &NSDictionary<NSPasteboardReadingOptionKey, AnyObject>,
      _told: &DynBlock<dyn Fn(NonNull<NSDraggingItem>, isize, NonNull<Bool>)>,
    ) {
    }

    #[unsafe(method(springLoadingHighlight))]
    fn highlight(&self) -> NSSpringLoadingHighlight {
      NSSpringLoadingHighlight::None
    }

    #[unsafe(method(resetSpringLoading))]
    fn reset(&self) {}
  }
);

impl Drag {
  pub(super) fn new(
    window: Retained<NSWindow>,
    board: Retained<NSPasteboard>,
    source: Option<Retained<View>>,
    at: NSPoint,
  ) -> Retained<Self> {
    thread_local! {
      static LAST: Cell<isize> = const { Cell::new(0) };
    }
    let number = LAST.get() + 1;
    LAST.set(number);
    let this = Self::alloc(window.mtm()).set_ivars(Carried {
      board,
      source,
      window,
      at: Cell::new(at),
      number,
    });
    // SAFETY: the initializer of `NSObject`.
    unsafe { msg_send![super(this), init] }
  }

  pub(super) fn is_at(&self, at: NSPoint) -> &ProtocolObject<dyn NSDraggingInfo> {
    self.ivars().at.set(at);
    ProtocolObject::from_ref(self)
  }
}

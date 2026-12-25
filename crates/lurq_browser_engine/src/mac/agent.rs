//! What `lurq_browser` does in a page for an agent. On Windows the DevTools protocol does it.

use std::{
  cell::{Cell, RefCell},
  rc::Rc,
  time::Duration,
};

use block2::RcBlock;
use objc2::{AnyThread, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{
  NSBitmapImageFileType, NSBitmapImageRep, NSCalibratedRGBColorSpace, NSColor, NSColorSpace, NSGraphicsContext,
  NSImage, NSImageCompressionFactor, NSRectFill,
};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSData, NSDictionary, NSError, NSNumber, NSPoint, NSRect, NSSize};
use objc2_web_kit::{WKNavigation, WKPDFConfiguration, WKSnapshotConfiguration};
use serde_json::Value;

use super::{Way, hosted::Hosted, mtm, turns, world};
use crate::{Error, Page, Pending, pending::Promise};

/// A press that nothing in the page hears is waited for no longer.
const HEARD: Duration = Duration::from_millis(500);
const QUALITY: f64 = 0.8;

type Taken = Box<dyn FnOnce(Result<(), Error>)>;

/// How many presses were given, how many the page has heard, and who waits for them.
#[derive(Default)]
pub(super) struct Presses {
  given: Cell<u32>,
  came: Cell<u32>,
  waits: RefCell<Vec<Taken>>,
}

impl Page {
  /// The documents in the page, its own first.
  #[doc(hidden)]
  pub fn frames(&self) -> Pending<Vec<String>> {
    self.ask(|page, answer| {
      let frames = page.frames.borrow();
      // SAFETY: WebKit gave whole frames.
      let mut all: Vec<_> = frames
        .iter()
        .map(|(name, frame)| (unsafe { !frame.isMainFrame() }, name.clone()))
        .collect();
      all.sort();
      answer.keep(Ok(all.into_iter().map(|(_, name)| name).collect()));
    })
  }

  /// What an expression gives in a document, in a world that the page's scripts have no part in.
  #[doc(hidden)]
  pub fn ask_frame(&self, frame: &str, asked: &str) -> Pending<Value> {
    let (frame, asked) = (frame.to_owned(), asked.to_owned());
    self.ask(move |page, answer| {
      let there = page.frames.borrow().get(&frame).cloned();
      match there {
        Some(there) => world::ask(&page.view, Some(&there), &asked, |said| answer.keep(said)),
        None => answer.keep(Err(Error::Refused("the document is there no more".into()))),
      }
    })
  }

  /// Goes to an address, and says once its document is there, or why it is not.
  #[doc(hidden)]
  pub fn load(&self, address: &str) -> Pending<Result<(), String>> {
    let way = Way::To(address.to_owned());
    self.ask(move |page, answer| match page.act(way) {
      Some(goes) => drop(page.plan.loads.replace(Some((goes, answer)))),
      None => answer.keep(Ok(Err("it is no address".into()))),
    })
  }

  /// The pixel, as input is told in, of a point in CSS pixels.
  #[doc(hidden)]
  pub fn pixel_of(&self, (x, y): (f64, f64)) -> Pending<(i32, i32)> {
    self.ask(move |page, answer| {
      let side = |side: f64| (side * page.scale.get()).round() as i32;
      answer.keep(Ok((side(x), side(y))));
    })
  }

  /// Once the page has done what it does of the keys and presses it was given.
  #[doc(hidden)]
  pub fn takes(&self) -> Pending<()> {
    self.ask(|page, answer| page.once_taken(Box::new(|said| answer.keep(said))))
  }

  /// A JPEG of what is in view, or of the whole page, no taller than so. In CSS pixels.
  #[doc(hidden)]
  pub fn picture(&self, whole: Option<f64>) -> Pending<Vec<u8>> {
    self.ask(move |page, answer| page.pictures(whole, answer))
  }
}

impl Hosted {
  /// What came of a load, or of any.
  pub(super) fn is_there(&self, of: Option<&WKNavigation>, said: Result<(), String>) {
    let is = |(goes, _): &mut (Retained<WKNavigation>, _)| of.is_none_or(|of| **goes == *of);
    let waits = self.plan.loads.borrow_mut().take_if(is);
    if let Some((_, waits)) = waits {
      waits.keep(Ok(said));
    }
  }

  pub(super) fn is_pressed(self: &Rc<Self>) {
    let presses = &self.presses;
    let given = presses.given.get() + 1;
    presses.given.set(given);
    let page = Rc::downgrade(self);
    turns::after(HEARD, move || {
      if let Some(page) = page.upgrade() {
        page.presses_came(given);
      }
    });
  }

  pub(super) fn press_came(self: &Rc<Self>) {
    self.presses_came(self.presses.came.get() + 1);
  }

  fn presses_came(self: &Rc<Self>, count: u32) {
    let presses = &self.presses;
    presses.came.set(presses.came.get().max(count).min(presses.given.get()));
    if presses.came == presses.given {
      for then in presses.waits.take() {
        self.once_taken(then);
      }
    }
  }

  /// WebKit gives the page its presses one after another, and a script may be asked before the last.
  pub(crate) fn eval_after_input(self: &Rc<Self>, script: &str, answer: Promise<Value>) {
    let (page, script) = (Rc::downgrade(self), script.to_owned());
    self.once_taken(Box::new(move |said| match (said, page.upgrade()) {
      (Ok(()), Some(page)) => page.eval(&script, answer),
      (Ok(()), None) => answer.keep(Err(Error::Gone)),
      (Err(why), _) => answer.keep(Err(why)),
    }));
  }

  fn once_taken(self: &Rc<Self>, then: Taken) {
    if self.presses.came != self.presses.given {
      return self.presses.waits.borrow_mut().push(then);
    }
    if self.hand.has_keys() {
      let page = Rc::downgrade(self);
      return turns::after(Duration::from_millis(5), move || {
        if let Some(page) = page.upgrade() {
          page.once_taken(then);
        }
      });
    }
    // It was heard before the page did anything of it.
    self.once_answers(then);
  }

  fn pictures(self: &Rc<Self>, whole: Option<f64>, answer: Promise<Vec<u8>>) {
    let page = Rc::downgrade(self);
    let sides = "[innerWidth, innerHeight, document.documentElement?.scrollHeight ?? 0]";
    world::ask(&self.view, None, sides, move |said| {
      let sides = said.map(|said| [0, 1, 2].map(|side| said[side].as_f64().unwrap_or_default()));
      let (Some(page), Ok([width, height, all])) = (page.upgrade(), sides) else {
        return answer.keep(Err(Error::Refused("the page does not say how large it is".into())));
      };
      let height = whole.map_or(height, |tallest| all.max(height).min(tallest));
      let answered = world::once(move |given: Result<Retained<NSImage>, Error>| {
        let written = given.and_then(|given| jpeg(&given, (width, height)).ok_or(Error::Refused("no picture".into())));
        answer.keep(written);
      });
      let points = page.scale.get() / page.points.get();
      let of = CGRect::new(CGPoint::ZERO, CGSize::new(width * points, height * points));
      match whole {
        Some(_) => page.draws(of, answered),
        None => page.takes_picture(of, answered),
      }
    });
  }

  /// What is in view.
  fn takes_picture(&self, of: CGRect, answered: impl Fn(Result<Retained<NSImage>, Error>) + 'static) {
    let taken = RcBlock::new(move |image: *mut NSImage, why: *mut NSError| {
      // SAFETY: WebKit gives one of the two.
      answered(unsafe { Retained::retain(image).ok_or_else(|| refused(why)) });
    });
    // SAFETY: called on the main thread.
    unsafe {
      let set = WKSnapshotConfiguration::new(mtm());
      set.setRect(of);
      self
        .view
        .takeSnapshotWithConfiguration_completionHandler(Some(&set), &taken);
    }
  }

  /// A snapshot has nothing of what is out of view, and a document of WebKit's has it.
  fn draws(&self, of: CGRect, answered: impl Fn(Result<Retained<NSImage>, Error>) + 'static) {
    let drawn = RcBlock::new(move |pages: *mut NSData, why: *mut NSError| {
      // SAFETY: WebKit gives one of the two.
      let image = unsafe { Retained::retain(pages) }.and_then(|pages| NSImage::initWithData(NSImage::alloc(), &pages));
      answered(image.ok_or_else(|| unsafe { refused(why) }));
    });
    // SAFETY: called on the main thread.
    unsafe {
      let set = WKPDFConfiguration::new(mtm());
      set.setRect(of);
      self
        .view
        .createPDFWithConfiguration_completionHandler(Some(&set), &drawn);
    }
  }
}

/// # Safety
///
/// An error, or null.
unsafe fn refused(why: *mut NSError) -> Error {
  // SAFETY: as above.
  let why = unsafe { Retained::retain(why) };
  Error::Refused(why.map_or_else(|| "no picture".to_owned(), |why| why.localizedDescription().to_string()))
}

/// With one pixel for each of the page's.
fn jpeg(image: &NSImage, (width, height): (f64, f64)) -> Option<Vec<u8>> {
  let whole = NSRect::new(NSPoint::ZERO, NSSize::new(width.round(), height.round()));
  // SAFETY: the picture is its own memory, and the names are AppKit's own.
  unsafe {
    let drawn = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
      NSBitmapImageRep::alloc(),
      std::ptr::null_mut(),
      width.round() as isize,
      height.round() as isize,
      8,
      4,
      true,
      false,
      NSCalibratedRGBColorSpace,
      0,
      0,
    )?;
    let drawn = drawn.bitmapImageRepByRetaggingWithColorSpace(&NSColorSpace::sRGBColorSpace())?;
    let into = NSGraphicsContext::graphicsContextWithBitmapImageRep(&drawn)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&into));
    NSColor::whiteColor().setFill();
    NSRectFill(whole);
    image.drawInRect(whole);
    into.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();
    let quality = NSNumber::new_f64(QUALITY);
    let set: Retained<NSDictionary<_, AnyObject>> =
      NSDictionary::from_slices(&[NSImageCompressionFactor], &[quality.as_ref()]);
    let written = drawn.representationUsingType_properties(NSBitmapImageFileType::JPEG, &set)?;
    Some(written.to_vec())
  }
}

//! The frames of a page, as ScreenCaptureKit takes them from its window. A program needs no right to record the screen
//! for its own windows.

use std::{
  cell::{Cell, RefCell},
  ffi::c_void,
  ptr::NonNull,
  sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
  },
  time::Duration,
};

use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::{
  AllocAnyThread, DefinedClass, define_class, msg_send,
  rc::Retained,
  runtime::{NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_core_foundation::CFRetained;
use objc2_core_graphics::kCGColorSpaceSRGB;
use objc2_core_media::{CMSampleBuffer, CMTime};
use objc2_core_video::{CVPixelBuffer, CVPixelBufferGetHeight, CVPixelBufferGetWidth, kCVPixelFormatType_32BGRA};
use objc2_foundation::NSError;
use objc2_screen_capture_kit::{
  SCContentFilter, SCShareableContent, SCStream, SCStreamConfiguration, SCStreamDelegate, SCStreamOutput,
  SCStreamOutputType,
};

use super::{Host, turns, turns::Queue};
use crate::{Frame, FrameSink, FrameStats};

/// One on the screen, one drawn by the card, one ready, and those the system writes meanwhile.
const BUFFERS: isize = 6;
/// With so many held the system may have none to draw in. Before macOS 27 it gives what it could not draw then once the
/// page changes again, so it is made to once no more than `FEW` are held. An app may hold that many all the time, and
/// one frame more must not ask for another.
const MANY: usize = 4;
const FEW: usize = 2;
/// A capture that could not begin, or was ended by the system, is begun again.
const AGAIN: Duration = Duration::from_millis(100);
/// What the system was asked for as its service lost this program is never answered: it is asked again.
const LATE: Duration = Duration::from_secs(1);
/// A capture that has given no frame is given up, and another begun: the system may say that it began and give none.
/// Each after it is waited for twice as long.
const BEGINS: Duration = Duration::from_secs(2);
const TWICE: u32 = 4;

/// A frame: a `CVPixelBuffer` of one plane of `BGRA`, on a surface of the system's (`IOSurface`). The system draws in
/// it again once this is dropped.
pub struct Picture(CFRetained<CVPixelBuffer>, Arc<Bell>);

// SAFETY: a buffer of CoreVideo's may be held, read and let go of from any thread.
unsafe impl Send for Picture {}
// SAFETY: as above.
unsafe impl Sync for Picture {}

impl Drop for Picture {
  fn drop(&mut self) {
    let held = self.1.held.fetch_sub(1, Ordering::AcqRel) - 1;
    if held <= FEW && self.1.was_full.swap(false, Ordering::AcqRel) {
      let id = self.1.id;
      Queue.run(move || {
        if let Some(plan) = Host::plan(id) {
          plan.stage().is_drawn_again();
        }
      });
    }
  }
}

impl Picture {
  /// The `CVPixelBufferRef`, held for as long as this is.
  pub fn as_ptr(&self) -> NonNull<c_void> {
    CFRetained::as_ptr(&self.0).cast()
  }
}

/// Of a page: what it is told from any thread, and what is counted of its frames.
#[derive(Default)]
pub(crate) struct Bell {
  id: u64,
  is_rung: AtomicBool,
  /// The size of the frames wanted now: both sides in one number.
  wanted: AtomicU64,
  /// How many frames are held, and whether so many were that one may have been missed.
  held: AtomicUsize,
  was_full: AtomicBool,
  pub(crate) stats: Mutex<FrameStats>,
}

impl Bell {
  pub(super) fn of(id: u64) -> Self {
    Self { id, ..Self::default() }
  }

  pub(crate) fn look(self: &Arc<Self>) {
    if !self.is_rung.swap(true, Ordering::AcqRel) {
      let bell = Arc::clone(self);
      Queue.run(move || {
        bell.is_rung.store(false, Ordering::Release);
        if let Some(plan) = Host::plan(bell.id) {
          plan.is_looked_at();
        }
      });
    }
  }

  pub(crate) fn stop(&self) {}

  fn captured(&self) -> u64 {
    self.stats.lock().unwrap().captured
  }
}

fn both((width, height): (u32, u32)) -> u64 {
  u64::from(width) << 32 | u64::from(height)
}

struct Taken {
  sink: Arc<dyn FrameSink>,
  bell: Arc<Bell>,
}

define_class!(
  // SAFETY: an object of its own, whose parts may be used from any thread.
  #[unsafe(super(NSObject))]
  #[ivars = Taken]
  struct Takes;

  unsafe impl NSObjectProtocol for Takes {}

  unsafe impl SCStreamOutput for Takes {
    #[unsafe(method(stream:didOutputSampleBuffer:ofType:))]
    fn took(&self, _stream: &SCStream, sample: &CMSampleBuffer, _kind: SCStreamOutputType) {
      // SAFETY: the sample is whole. One that brings nothing new has no picture.
      let Some(picture) = (unsafe { sample.image_buffer() }) else {
        return;
      };
      let Taken { sink, bell } = self.ivars();
      let size = (
        CVPixelBufferGetWidth(&picture) as u32,
        CVPixelBufferGetHeight(&picture) as u32,
      );
      let is_wanted = bell.wanted.load(Ordering::Acquire) == both(size);
      {
        let mut stats = bell.stats.lock().unwrap();
        stats.captured += 1;
        stats.shown += u64::from(is_wanted);
      }
      if is_wanted {
        if bell.held.fetch_add(1, Ordering::AcqRel) + 1 >= MANY {
          bell.was_full.store(true, Ordering::Release);
        }
        sink.show(Frame {
          size,
          picture: Picture(picture, Arc::clone(bell)),
        });
      }
    }
  }

  unsafe impl SCStreamDelegate for Takes {
    #[unsafe(method(stream:didStopWithError:))]
    fn stopped(&self, _stream: &SCStream, _why: &NSError) {
      let id = self.ivars().bell.id;
      Queue.run(move || {
        if let Some(plan) = Host::plan(id) {
          plan.capture.fell();
        }
      });
    }
  }
);

struct Running {
  stream: Retained<SCStream>,
  _takes: Retained<Takes>,
  _queue: DispatchRetained<DispatchQueue>,
}

/// Runs while the page is seen.
pub(super) struct Capture {
  bell: Arc<Bell>,
  sink: Arc<dyn FrameSink>,
  interval: Option<Duration>,
  /// The window's number and the size in pixels, where frames are wanted.
  wanted: Cell<Option<(isize, (u32, u32))>>,
  running: RefCell<Option<Running>>,
  /// How many gave no frame, one after another.
  silent: Cell<u32>,
  /// By its number: what was begun before the last change comes to nothing.
  turn: Cell<u64>,
}

impl Capture {
  pub(super) fn new(bell: Arc<Bell>, sink: Arc<dyn FrameSink>, rate: Option<f64>) -> Self {
    Self {
      bell,
      sink,
      interval: rate.map(|rate| Duration::from_secs_f64(1.0 / rate.max(0.1))),
      wanted: Cell::new(None),
      running: RefCell::new(None),
      silent: Cell::default(),
      turn: Cell::new(0),
    }
  }

  fn setting(&self, (width, height): (u32, u32)) -> Retained<SCStreamConfiguration> {
    // SAFETY: each is a plain value of the kind asked for.
    unsafe {
      let set = SCStreamConfiguration::new();
      set.setWidth(width as usize);
      set.setHeight(height as usize);
      set.setPixelFormat(kCVPixelFormatType_32BGRA);
      set.setColorSpaceName(kCGColorSpaceSRGB);
      set.setShowsCursor(false);
      set.setIgnoreShadowsSingleWindow(true);
      set.setQueueDepth(BUFFERS);
      // As often as the display is drawn, where it is not told.
      let seconds = self.interval.map_or(0.0, |interval| interval.as_secs_f64());
      set.setMinimumFrameInterval(CMTime::with_seconds(seconds, 600_000));
      set
    }
  }

  pub(super) fn begin(&self, window: isize, size: (u32, u32)) {
    let wanted = Some((window, size));
    if self.wanted.replace(wanted) == wanted {
      return;
    }
    self.bell.wanted.store(both(size), Ordering::Release);
    match &*self.running.borrow() {
      Some(running) => {
        // SAFETY: the stream runs, and is given a setting of its own.
        unsafe {
          running
            .stream
            .updateConfiguration_completionHandler(&self.setting(size), None);
        }
      }
      None => {
        self.turn.set(self.turn.get() + 1);
        self.find();
      }
    }
  }

  pub(super) fn end(&self) {
    self.wanted.set(None);
    self.bell.wanted.store(0, Ordering::Release);
    self.turn.set(self.turn.get() + 1);
    if let Some(running) = self.running.take() {
      // SAFETY: it ends by itself.
      unsafe { running.stream.stopCaptureWithCompletionHandler(None) };
    }
  }

  fn fell(&self) {
    let wanted = self.wanted.get();
    self.end();
    if let Some((window, size)) = wanted {
      self.wait(window, size);
    }
  }

  fn wait(&self, window: isize, size: (u32, u32)) {
    self.later(AGAIN, move |capture| capture.begin(window, size));
  }

  /// Has it done after a while, unless something changed.
  fn later(&self, delay: Duration, work: impl FnOnce(&Self) + 'static) {
    let (id, turn) = (self.bell.id, self.turn.get());
    turns::after(delay, move || {
      if let Some(plan) = Host::plan(id).filter(|plan| plan.capture.turn.get() == turn) {
        work(&plan.capture);
      }
    });
  }

  /// Asks the system for the window as what may be captured.
  fn find(&self) {
    let (id, turn) = (self.bell.id, self.turn.get());
    let found = RcBlock::new(move |all: *mut SCShareableContent, _why: *mut NSError| {
      // SAFETY: the system gives a list, or none.
      let all = unsafe { Retained::retain(all) }.map(Given);
      Queue.run(move || {
        if let Some(plan) = Host::plan(id).filter(|plan| plan.capture.turn.get() == turn) {
          plan.capture.start(all);
        }
      });
    });
    // SAFETY: the block may be called from any thread.
    unsafe { SCShareableContent::getCurrentProcessShareableContentWithCompletionHandler(&found) };
    self.later(LATE, |capture| {
      if capture.running.borrow().is_none() {
        capture.find();
      }
    });
  }

  fn start(&self, all: Option<Given>) {
    let Some((number, size)) = self.wanted.get().filter(|_| self.running.borrow().is_none()) else {
      return;
    };
    let is_running = all.and_then(|Given(all)| {
      // SAFETY: the window is of this program, and the parts of the stream are held for as long as it runs.
      unsafe {
        let window = all
          .windows()
          .iter()
          .find(|window| window.windowID() as isize == number)?;
        let filter = SCContentFilter::initWithDesktopIndependentWindow(SCContentFilter::alloc(), &window);
        let this = Takes::alloc().set_ivars(Taken {
          sink: Arc::clone(&self.sink),
          bell: Arc::clone(&self.bell),
        });
        let takes: Retained<Takes> = msg_send![super(this), init];
        let stream = SCStream::initWithFilter_configuration_delegate(
          SCStream::alloc(),
          &filter,
          &self.setting(size),
          Some(ProtocolObject::from_ref(&*takes)),
        );
        let queue = DispatchQueue::new("browser frames", None);
        stream
          .addStreamOutput_type_sampleHandlerQueue_error(
            ProtocolObject::from_ref(&*takes),
            SCStreamOutputType::Screen,
            Some(&queue),
          )
          .ok()?;
        let (id, turn) = (self.bell.id, self.turn.get());
        let begun = RcBlock::new(move |why: *mut NSError| {
          if why.is_null() {
            return;
          }
          Queue.run(move || {
            if let Some(plan) = Host::plan(id).filter(|plan| plan.capture.turn.get() == turn) {
              plan.capture.fell();
            }
          });
        });
        stream.startCaptureWithCompletionHandler(Some(&begun));
        *self.running.borrow_mut() = Some(Running {
          stream,
          _takes: takes,
          _queue: queue,
        });
        let (before, silent) = (self.bell.captured(), self.silent.get());
        self.later(BEGINS * (1 << silent), move |capture| {
          let is_silent = capture.bell.captured() == before;
          capture.silent.set(if is_silent { TWICE.min(silent + 1) } else { 0 });
          if is_silent {
            capture.fell();
          }
        });
        Some(())
      }
    });
    if is_running.is_none() {
      self.fell();
    }
  }
}

impl Drop for Capture {
  fn drop(&mut self) {
    self.end();
  }
}

/// The system's list, on its way to the main thread.
struct Given(Retained<SCShareableContent>);

// SAFETY: it is only read, and by one thread at a time.
unsafe impl Send for Given {}

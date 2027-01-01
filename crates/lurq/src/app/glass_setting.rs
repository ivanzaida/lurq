//! What the person set for the system's glass: the Liquid Glass setting of iOS and macOS, which says how much
//! shows through it. lurq's own glass follows it (see [`GlassLevel`](crate::layout::glass::GlassLevel)).
//!
//! No public API tells it, so it is read where the system keeps it, in the person's defaults: a key Apple does not
//! document and may rename. Where the key is not there, or holds something else, nothing is told, and a glass looks
//! as at the system's default.
//!
//! - **macOS**: `NSGlassTintAmount` of the person's defaults, 0 to 1. A change is heard at once (`GlassWatch`).
//! - **iOS**: `UIViewGlassTintAmount` of `com.apple.UIKit`, 0 to 1; where there is none,
//!   `UIViewGlassLegibilitySetting`, iOS 26's choice of two, whose 1 is "Tinted". It is read again each turn of the
//!   loop, so a change is taken when the app comes back from the settings.

#[cfg(target_os = "macos")]
use objc2::msg_send;
use objc2::{rc::Retained, runtime::AnyObject};
use objc2_foundation::{NSNumber, NSString};

/// How much is to show through glass, 0 the clearest and 1 the most tinted. `None` where the system does not say.
#[cfg(target_os = "macos")]
pub(crate) fn glass_level() -> Option<f32> {
  as_level(default_of(KEY)?)
}

#[cfg(target_os = "ios")]
pub(crate) fn glass_level() -> Option<f32> {
  if let Some(level) = default_of("UIViewGlassTintAmount").and_then(as_level) {
    return Some(level);
  }
  // 1 is "Tinted". The other is "Clear", which is the system's default look and no clearer than it.
  let tinted = default_of("UIViewGlassLegibilitySetting").and_then(number)? == 1.0;
  tinted.then_some(1.0)
}

/// The key macOS keeps the setting in.
#[cfg(target_os = "macos")]
const KEY: &str = "NSGlassTintAmount";

fn number(value: Retained<AnyObject>) -> Option<f32> {
  Some(value.downcast::<NSNumber>().ok()?.as_f32())
}

fn as_level(value: Retained<AnyObject>) -> Option<f32> {
  number(value)
    .filter(|level| level.is_finite())
    .map(|level| level.clamp(0.0, 1.0))
}

/// What the person's defaults hold for `key`, which another program may just have changed.
#[cfg(target_os = "macos")]
fn default_of(key: &str) -> Option<Retained<AnyObject>> {
  // SAFETY: the messages are `NSUserDefaults`' own, with the types its headers give them.
  unsafe {
    let defaults: Option<Retained<AnyObject>> = msg_send![objc2::class!(NSUserDefaults), standardUserDefaults];
    msg_send![&*defaults?, objectForKey: &*NSString::from_str(key)]
  }
}

/// What UIKit's own defaults hold for `key`.
#[cfg(target_os = "ios")]
fn default_of(key: &str) -> Option<Retained<AnyObject>> {
  #[link(name = "CoreFoundation", kind = "framework")]
  unsafe extern "C" {
    fn CFPreferencesCopyAppValue(key: *const NSString, app: *const NSString) -> *mut AnyObject;
  }
  let (key, app) = (NSString::from_str(key), NSString::from_str("com.apple.UIKit"));
  // SAFETY: a `CFString` is an `NSString`, and what is copied is given to the caller to release.
  unsafe {
    Retained::from_raw(CFPreferencesCopyAppValue(
      Retained::as_ptr(&key),
      Retained::as_ptr(&app),
    ))
  }
}

/// Wakes the app's loop when the person changes the setting, for as long as it is kept: an app behind the
/// system's settings may have no other turn.
#[cfg(target_os = "macos")]
pub(crate) struct GlassWatch {
  observer: Retained<Observer>,
}

#[cfg(target_os = "macos")]
impl GlassWatch {
  pub(crate) fn new(wake: crate::app::window::WindowWaker) -> Self {
    use objc2::AnyThread;
    let observer = Observer::alloc().set_ivars(wake);
    // SAFETY: `init` is `NSObject`'s, and `NSUserDefaults` tells an observer of a key by the message it answers. It
    // is taken off before it goes.
    let observer: Retained<Observer> = unsafe {
      let observer: Retained<Observer> = msg_send![super(observer), init];
      let defaults: Retained<AnyObject> = msg_send![objc2::class!(NSUserDefaults), standardUserDefaults];
      let _: () = msg_send![&*defaults, addObserver: &*observer, forKeyPath: &*NSString::from_str(KEY), options: 0usize, context: std::ptr::null_mut::<std::ffi::c_void>()];
      observer
    };
    Self { observer }
  }
}

#[cfg(target_os = "macos")]
impl Drop for GlassWatch {
  fn drop(&mut self) {
    // SAFETY: it was added in `new`, for the same key.
    unsafe {
      let defaults: Retained<AnyObject> = msg_send![objc2::class!(NSUserDefaults), standardUserDefaults];
      let _: () = msg_send![&*defaults, removeObserver: &*self.observer, forKeyPath: &*NSString::from_str(KEY)];
    }
  }
}

#[cfg(target_os = "macos")]
objc2::define_class!(
  /// Hears that the setting changed.
  #[unsafe(super(objc2_foundation::NSObject))]
  #[name = "LurqGlassSettingObserver"]
  #[ivars = crate::app::window::WindowWaker]
  struct Observer;

  impl Observer {
    #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
    fn heard(
      &self,
      _key: Option<&AnyObject>,
      _of: Option<&AnyObject>,
      _change: Option<&AnyObject>,
      _context: *mut std::ffi::c_void,
    ) {
      use objc2::DefinedClass;
      (self.ivars())();
    }
  }
);

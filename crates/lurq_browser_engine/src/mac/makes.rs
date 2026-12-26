//! A web view, and what it is told of the page before anything is in it.

use objc2::{MainThreadOnly, rc::Retained, runtime::ProtocolObject};
use objc2_app_kit::NSColor;
use objc2_foundation::{NSProcessInfo, NSString, ns_string};
use objc2_web_kit::{
  WKAudiovisualMediaTypes, WKContentWorld, WKInactiveSchedulingPolicy, WKUserContentController, WKUserScript,
  WKUserScriptInjectionTime, WKWebViewConfiguration,
};

use super::{Result, ears::Ears, mtm, plan::Making, profile, view::View, world};

/// A view and who hears of it.
pub(super) struct Made {
  pub(super) view: Retained<View>,
  pub(super) ears: Retained<Ears>,
}

/// What Safari of the same system says of itself: sites go by it.
fn name() -> String {
  let system = NSProcessInfo::processInfo().operatingSystemVersion();
  let (major, minor) = (system.majorVersion, system.minorVersion);
  let safari = if major < 26 { major + 3 } else { major };
  format!("Version/{safari}.{minor} Safari/605.1.15")
}

fn made(of: u64, set: &WKWebViewConfiguration) -> Made {
  let ears = Ears::new(mtm(), of);
  // SAFETY: each is a plain value of the kind asked for, or an object that WebKit holds.
  unsafe {
    let ours = WKUserContentController::new(mtm());
    set.setUserContentController(&ours);
    set.setApplicationNameForUserAgent(Some(&NSString::from_str(&name())));
    set.setMediaTypesRequiringUserActionForPlayback(WKAudiovisualMediaTypes::Audio);
    let preferences = set.preferences();
    preferences.setElementFullscreenEnabled(false);
    preferences.setJavaScriptCanOpenWindowsAutomatically(true);
    preferences.setTabFocusesLinks(true);
    preferences.setInactiveSchedulingPolicy(WKInactiveSchedulingPolicy::Throttle);
    let view = View::new(mtm(), set);
    view.setNavigationDelegate(Some(ProtocolObject::from_ref(&*ears)));
    view.setUIDelegate(Some(ProtocolObject::from_ref(&*ears)));
    Made { view, ears }
  }
}

/// For a window a page asked for, before it is known whose it is. It goes nowhere until then.
pub(super) fn unclaimed(given: &WKWebViewConfiguration) -> Made {
  made(0, given)
}

pub(super) fn view(of: &Making) -> Result<Made> {
  let store = profile::store(of.engine, &of.options.profile)?;
  // SAFETY: called on the main thread.
  let made = unsafe {
    let set = WKWebViewConfiguration::new(mtm());
    set.setWebsiteDataStore(&store);
    made(of.id, &set)
  };
  furnish(of, &made);
  Ok(made)
}

/// Has the view be the page's.
pub(super) fn furnish(of: &Making, Made { view, ears }: &Made) {
  let options = &of.options;
  let (own, pages) = world::scripts(of);
  // SAFETY: called on the main thread, and the controller holds what it is given.
  unsafe {
    let ours = view.configuration().userContentController();
    let add = |script: &str, world: &WKContentWorld| {
      let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
        WKUserScript::alloc(mtm()),
        &NSString::from_str(script),
        WKUserScriptInjectionTime::AtDocumentStart,
        false,
        world,
      );
      ours.addUserScript(&script);
    };
    ours.addScriptMessageHandler_contentWorld_name(
      ProtocolObject::from_ref(&**ears),
      &world::own(),
      ns_string!("lurq"),
    );
    own.iter().for_each(|script| add(script, &world::own()));
    pages.iter().for_each(|script| add(script, &world::pages()));
    if let Some(agent) = &options.user_agent {
      view.setCustomUserAgent(Some(&NSString::from_str(agent)));
    }
    let [red, green, blue] = options.background.map(|side| f64::from(side) / 255.0);
    let under = NSColor::colorWithSRGBRed_green_blue_alpha(red, green, blue, 1.0);
    view.setUnderPageBackgroundColor(Some(&under));
  }
  ears.is_of(of.id);
}

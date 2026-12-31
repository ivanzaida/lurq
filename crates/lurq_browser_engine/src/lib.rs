//! Pages of the browser the system has (WebView2 on Windows, WebKit on macOS), drawn into textures that another
//! renderer draws from.
#![cfg(any(windows, target_os = "macos"))]

#[cfg(windows)]
use std::os::windows::io::OwnedHandle;
use std::sync::Arc;

mod console;
mod data;
mod error;
mod fields;
mod input;
mod journal;
mod kept;
mod life;
#[cfg(target_os = "macos")]
mod mac;
mod page;
mod patience;
mod pending;
mod request;
mod rules;
mod secrets;
mod settle;
mod settling;
mod site;
#[cfg(windows)]
mod win;

pub use data::{Area, Cookie, Data, Items, Profile, ProfileData, SameSite, Snapshot};
pub use error::Error;
pub use input::{Button, Dragged, Finger, Input, Key, Modifiers, Mouse};
pub use journal::{At, End, Entries, Entry, Journal, JournalOptions, Level, Listening, What};
pub use life::{Cause, Crash, Life, Part, Revive, Unseen};
#[cfg(target_os = "macos")]
use mac as sys;
pub use page::{Page, StaysAwake, Watch};
pub use pending::Pending;
pub use request::{
  Dialog, Fault, ListItem, MenuFor, MenuItem, MenuKind, Opens, Permission, PickerFor, PickerKind, Reply, Request,
  SignIn, Suggestion,
};
pub use rules::{Lasts, Otherwise, Question, Right, Rule, Rules, Sites};
#[doc(hidden)]
pub use secrets::{Held, Secrets};
use serde_json::Value;
pub use settle::{Settle, Settled};
pub use site::Site;
#[cfg(windows)]
pub use sys::Lease;
#[cfg(target_os = "macos")]
pub use sys::Picture;
pub use sys::{Engine, InWindow};
#[cfg(windows)]
use win as sys;

/// The page looks at it anew after `Page::look`.
pub trait FrameSink: Send + Sync + 'static {
  /// `None` where nobody sees the page: once it was seen, it is as `PageOptions::unseen` says.
  fn size(&self) -> Option<(u32, u32)>;
  /// Physical pixels per CSS pixel.
  fn scale(&self) -> f64;
  /// The card that draws the frames, by its LUID.
  #[cfg(windows)]
  fn adapter(&self) -> Option<(u32, i32)>;
  fn show(&self, frame: Frame);
  /// Where on the screen the page's top left corner is: a `<select>`'s list opens by it. In physical pixels; on macOS
  /// in points, from the top left corner of the main screen.
  fn place(&self) -> Option<(i32, i32)> {
    None
  }
}

#[cfg(target_os = "macos")]
pub struct Frame {
  /// Of whole points of the screen: it may be a pixel longer than what was asked for.
  pub size: (u32, u32),
  pub picture: Picture,
}

#[cfg(windows)]
pub struct Frame {
  pub size: (u32, u32),
  /// Every texture frames come in now, given when there is one more: the numbers of those before do not change.
  pub textures: Option<Textures>,
  /// The number of the frame's texture.
  pub texture: usize,
  /// The frame is written once the fence reaches the value.
  pub ready: u64,
  pub lease: Lease,
}

/// `B8G8R8A8_UNORM` textures of Direct3D 11 and their fence, shared by NT handles.
#[cfg(windows)]
pub struct Textures {
  pub textures: Vec<OwnedHandle>,
  pub fence: OwnedHandle,
}

/// Runs on the browser's thread and must not block: a request is answered later from another. What it gives back is
/// answered as `Request::by_default` does.
pub type OnRequest = Arc<dyn Fn(Request) -> Option<Request> + Send + Sync>;

#[derive(Clone)]
pub struct PageOptions {
  pub profile: Profile,
  /// One that holds the page it is of keeps the page open for good.
  pub on_request: OnRequest,
  /// Run in each document before its own.
  pub start_scripts: Vec<String>,
  pub runs_scripts: bool,
  pub user_agent: Option<String>,
  pub zoom: f64,
  /// On macOS a sound a script makes by `AudioContext` is heard still.
  pub muted: bool,
  /// Red, green and blue under a page that has no color of its own.
  pub background: [u8; 3],
  /// At most as many frames a second; on Windows before 11 24H2 it does nothing.
  pub frame_rate: Option<f64>,
  pub journal: JournalOptions,
  /// The browser opens its own lists and pickers, in windows of the system's, and asks the app for none
  /// (`Request::List`, `Request::Picker`).
  pub system_pickers: bool,
  /// What was typed in fields is kept in the profile, and offered again in a window of the system's. It does nothing
  /// on macOS.
  pub autofill: bool,
  pub unseen: Unseen,
  pub revive: Revive,
}

impl Default for PageOptions {
  fn default() -> Self {
    Self {
      profile: Profile::default(),
      on_request: Arc::new(Some),
      start_scripts: Vec::new(),
      runs_scripts: true,
      user_agent: None,
      zoom: 1.0,
      muted: false,
      background: [255; 3],
      frame_rate: None,
      journal: JournalOptions::default(),
      system_pickers: false,
      autofill: false,
      unseen: Unseen::default(),
      revive: Revive::default(),
    }
  }
}

#[derive(Clone, Debug, Default)]
pub struct EngineOptions {
  /// Every profile is in it, and none of the person's own browser. The app must be able to write there. On macOS the
  /// kept profiles are only named by it, and are where the system has them.
  pub folder: std::path::PathBuf,
  /// Of WebView2 alone. `--remote-debugging-port` lets any program on the machine drive the browser.
  pub switches: String,
  /// Of the browser's own words and of `Accept-Language`, as `uk` or `en-US`; the system's where it is empty, and on
  /// macOS always.
  pub language: String,
  /// So many of the pages that nobody sees may be awake at once, of those that may sleep (`Unseen::Asleep`). The one
  /// used longest ago sleeps first. With `None` only time puts them to sleep.
  pub awake: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum PageEvent {
  /// It takes what it is asked: once it is made, and again each time it was made anew, in another view: its browser
  /// fell, a load that was to bring it back was lost, or on macOS a script held it or it took the window another page
  /// opened. Told before it goes anywhere there, and so before the scripts of its document. One that comes back in its
  /// own view does not say it.
  Ready,
  Life(Life),
  Address(String),
  Title(String),
  Loading(bool),
  /// Another document is in the page, and its scripts are about to run.
  Document,
  History {
    back: bool,
    forward: bool,
  },
  /// An `IDC_*` number.
  Cursor(u32),
  /// A script closed its window, as a sign-in does once it is done. The page stays until it is let go of.
  CloseWanted,
  FullScreen(bool),
  /// How large the page is shown now: the person turned the wheel with Ctrl, or the app said so.
  Zoom(f64),
  /// Tab went past the page's last stop, or with `back` Shift+Tab past its first: the focus is to go on to what follows
  /// the page. WebKit does not tell of it.
  FocusLeaves {
    back: bool,
  },
}

pub(crate) type CdpResult = Result<Value, Error>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FrameStats {
  pub captured: u64,
  pub shown: u64,
}

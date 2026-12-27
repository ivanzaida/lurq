//! What a window's elements are to assistive tools: a screen reader, a magnifier, an automation client.
//!
//! An element says what it is with [`Semantics`] (its [`Role`], name, state and value), given to its
//! `.semantics(..)`; what it does not say is worked out from what it is (a button's name from its text, a text
//! box's role from its kind). The DevTools and the MCP server show it in ARIA's words (`a11y_role=button`), and
//! `describe("a11y_role", "button")` is read into the same semantics.

#[cfg(all(feature = "winit", any(windows, target_os = "macos")))]
pub(crate) mod accesskit;
mod action;
pub(crate) mod resolve;
mod role;
mod semantics;
pub(crate) mod text;
pub mod tree;
#[cfg(test)]
mod tree_tests;

pub use action::A11yAction;

/// How many times an element's ref said its semantics again since the process started
/// (`ElementRefMut::semantics`): what changes them with no pass, which a window's adapter looks for.
static SAID_AGAIN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(crate) fn said_again() {
  SAID_AGAIN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
}

#[cfg_attr(not(all(feature = "winit", any(windows, target_os = "macos"))), allow(dead_code))]
pub(crate) fn said() -> u64 {
  SAID_AGAIN.load(std::sync::atomic::Ordering::Relaxed)
}
pub use role::Role;
pub(crate) use semantics::words;
pub use semantics::{AutoComplete, Current, HasPopup, Live, Orientation, Semantics, Sort, Toggled};
pub use text::{A11yText, A11yTextPosition, A11yTextRun};
pub use tree::{A11yNode, A11yTree, A11yUpdate, Actions};

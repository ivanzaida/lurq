//! What a window's elements are to assistive tools: a screen reader, a magnifier, an automation client.
//!
//! An element says what it is with [`Semantics`] (its [`Role`], name, state and value), given to its
//! `.semantics(..)`; what it does not say is worked out from what it is (a button's name from its text, a text
//! box's role from its kind). The DevTools and the MCP server show it in ARIA's words (`a11y_role=button`), and
//! `describe("a11y_role", "button")` is read into the same semantics.

mod action;
pub(crate) mod resolve;
mod role;
mod semantics;
pub mod tree;
#[cfg(test)]
mod tree_tests;

pub use action::A11yAction;
pub use role::Role;
pub(crate) use semantics::words;
pub use semantics::{AutoComplete, Current, HasPopup, Live, Orientation, Semantics, Sort, Toggled};
pub use tree::{A11yNode, A11yTree, A11yUpdate, Actions};

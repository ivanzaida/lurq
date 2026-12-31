use std::fmt;

use crate::Error;

/// What kept a tool from being done, for an app that treats one otherwise than another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Why {
  /// A person was in the page for as long as `AgentOptions::patience`: it may be tried again once they left it
  /// (`WebPage::is_persons`).
  ByPerson,
  /// The app did not allow the tool or the press, or opened no page where one was asked for.
  NotAllowed,
  /// The page does not answer, crashed, or is gone: `WebPage::life` says how it is.
  NoAnswer,
  /// All else, as what the agent asked for wrongly.
  Other,
}

/// What went wrong with a tool ([`Desk::run`](super::Desk::run)). Its `Display` is the words for the agent, as
/// [`Desk::call`](super::Desk::call) gives them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure {
  pub why: Why,
  /// Something was done in the page before that, or may have been: it is not simply to be done again. That a page was
  /// scrolled to a node does not count.
  pub is_begun: bool,
  says: String,
}

impl Failure {
  pub(super) fn new(why: Why, says: impl Into<String>) -> Self {
    Self {
      why,
      is_begun: false,
      says: says.into(),
    }
  }

  pub(super) fn not_allowed() -> Self {
    Self::new(Why::NotAllowed, "the app did not allow this")
  }

  pub(super) fn begun(self) -> Self {
    Self { is_begun: true, ..self }
  }

  pub(super) fn begun_if(self, is_begun: bool) -> Self {
    if is_begun { self.begun() } else { self }
  }

  /// Of what only looked.
  pub(super) fn not_begun(self) -> Self {
    Self {
      is_begun: false,
      ..self
    }
  }

  /// The same with more said of it.
  pub(super) fn saying(self, says: impl FnOnce(&str) -> String) -> Self {
    Self {
      says: says(&self.says),
      ..self
    }
  }
}

impl fmt::Display for Failure {
  fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
    f.write_str(&self.says)
  }
}

impl std::error::Error for Failure {}

impl From<String> for Failure {
  fn from(says: String) -> Self {
    Self::new(Why::Other, says)
  }
}

impl From<&str> for Failure {
  fn from(says: &str) -> Self {
    Self::new(Why::Other, says)
  }
}

impl From<Error> for Failure {
  fn from(error: Error) -> Self {
    let why = match error {
      Error::NoBrowser(_) | Error::Gone | Error::Crashed | Error::Late => Why::NoAnswer,
      _ => Why::Other,
    };
    Self::new(why, error.to_string())
  }
}

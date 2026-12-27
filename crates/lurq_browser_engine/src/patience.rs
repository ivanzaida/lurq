//! For how long a page that fell is waited for as it is loaded again.

use std::time::Duration;

/// It is looked at so often. The looks are counted and not the time: a machine that slept was not waiting.
pub(crate) const LOOK: Duration = Duration::from_secs(1);
/// What the browser does by itself takes a moment, and some seconds on a machine that is busy.
const BROWSER: u32 = 10;
/// A server may take its time. Chromium waits for one for ever, Firefox for five minutes.
const SERVER: u32 = 300;

/// Whom the page waits for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WaitsFor {
  /// To begin, or to show what came.
  Browser,
  /// It was asked for the document and has not answered.
  Server,
  /// Or a person: a sign-in.
  App,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Verdict {
  Waits,
  /// It will not come by itself.
  Lost,
  /// Asked again, the server would only be asked twice.
  Unanswered,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Patience {
  browser: u32,
  server: u32,
}

impl Patience {
  pub(crate) fn look(&mut self, waits: WaitsFor) -> Verdict {
    match waits {
      WaitsFor::Browser => self.browser += 1,
      WaitsFor::Server => self.server += 1,
      WaitsFor::App => {}
    }
    if self.browser >= BROWSER {
      Verdict::Lost
    } else if self.server >= SERVER {
      Verdict::Unanswered
    } else {
      Verdict::Waits
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  /// After how many looks it is no longer waited for, and why.
  fn ends(waits: impl Fn(u32) -> WaitsFor) -> Option<(u32, Verdict)> {
    let mut patience = Patience::default();
    (1..=1000)
      .map(|look| (look, patience.look(waits(look))))
      .find(|(_, verdict)| *verdict != Verdict::Waits)
  }

  #[test]
  fn a_browser_that_shows_nothing_is_not_waited_for_long() {
    assert_eq!(ends(|_| WaitsFor::Browser), Some((10, Verdict::Lost)));
  }

  #[test]
  fn a_slow_server_is_not_cut_short() {
    let slow = |look| {
      if look <= 200 {
        WaitsFor::Server
      } else {
        WaitsFor::Browser
      }
    };
    assert_eq!(ends(slow), Some((210, Verdict::Lost)));
    assert_eq!(ends(|_| WaitsFor::Server), Some((300, Verdict::Unanswered)));
  }

  #[test]
  fn the_app_and_a_person_have_all_the_time() {
    assert_eq!(ends(|_| WaitsFor::App), None);
    let signs_in = |look| {
      if look % 2 == 0 {
        WaitsFor::App
      } else {
        WaitsFor::Browser
      }
    };
    assert_eq!(ends(signs_in), Some((19, Verdict::Lost)));
  }
}

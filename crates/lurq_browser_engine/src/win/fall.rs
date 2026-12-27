use webview2_com::{Microsoft::Web::WebView2::Win32::*, ProcessFailedEventHandler};
use windows::core::{Interface, Result};

use super::hosted::text;
use crate::{Cause, Crash, Part};

/// As WebView2 describes it, in English on every machine.
const LOADS: &str = "Network Service";

pub(super) enum Fall {
  Ended(Crash),
  /// Said again and again while it lasts, and only where a person's press or key waits for the page.
  Stuck,
  /// The process that loads for every page ended, and each load that was under way with it.
  Cut,
}

/// The browser brings its other processes, the card's among them, back by itself, and of those nothing is told but
/// where loads end with one.
pub(super) fn hear(view: &ICoreWebView2, told: impl Fn(Fall) + 'static) -> Result<()> {
  let handler = ProcessFailedEventHandler::create(Box::new(move |_, failed| {
    let Some(failed) = failed else { return Ok(()) };
    let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
    unsafe { failed.ProcessFailedKind(&mut kind)? };
    let more: ICoreWebView2ProcessFailedEventArgs2 = failed.cast()?;
    let of = match kind {
      COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED => Part::Browser,
      COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED => Part::Page,
      COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED => Part::Frame,
      COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE => {
        told(Fall::Stuck);
        return Ok(());
      }
      COREWEBVIEW2_PROCESS_FAILED_KIND_UTILITY_PROCESS_EXITED => {
        let what = unsafe { text(|out| more.ProcessDescription(out)) };
        if what.as_deref() == Some(LOADS) {
          told(Fall::Cut);
        }
        return Ok(());
      }
      _ => return Ok(()),
    };
    let (mut reason, mut code) = (COREWEBVIEW2_PROCESS_FAILED_REASON::default(), 0);
    unsafe {
      more.Reason(&mut reason)?;
      more.ExitCode(&mut code)?;
    }
    let why = match reason {
      COREWEBVIEW2_PROCESS_FAILED_REASON_CRASHED => Cause::Crashed,
      COREWEBVIEW2_PROCESS_FAILED_REASON_TERMINATED => Cause::Killed,
      COREWEBVIEW2_PROCESS_FAILED_REASON_OUT_OF_MEMORY => Cause::NoMemory,
      COREWEBVIEW2_PROCESS_FAILED_REASON_LAUNCH_FAILED => Cause::NotStarted,
      _ => Cause::Unknown,
    };
    told(Fall::Ended(Crash { of, why, code }));
    Ok(())
  }));
  let mut token = 0;
  unsafe { view.add_ProcessFailed(&handler, &mut token) }
}

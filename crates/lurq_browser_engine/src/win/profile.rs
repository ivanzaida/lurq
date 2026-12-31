use std::{
  any::Any,
  cell::{Cell, RefCell},
  collections::HashMap,
  time::Duration,
};

use webview2_com::{CreateCoreWebView2CompositionControllerCompletedHandler, Microsoft::Web::WebView2::Win32::*};
use windows::{
  System::{DispatcherQueue, DispatcherQueueHandler},
  Win32::{Foundation::HWND, UI::WindowsAndMessaging::PostQuitMessage},
  core::{Error, HSTRING, Interface, Result},
};

use super::{
  HOST, Host, asked, data,
  fall::{self, Fall},
  turns,
};
use crate::{Crash, Data, Part, Profile, pending::pending};

/// The browser has let go of a profile long before, though it has much to do.
const GONE: Duration = Duration::from_secs(20);

/// The number WebView2 has a temporary profile by, beside its name.
pub(super) type Slots = HashMap<Profile, usize>;

/// WebView2 leaves a folder on the disk for each name there was, so that of a profile that is gone is taken again.
fn slot(slots: &mut Slots, profile: &Profile) -> usize {
  let of_the_name = slots.iter().filter(|(of, _)| of.name() == profile.name());
  let taken: Vec<_> = of_the_name.map(|(_, slot)| *slot).collect();
  let free = (0..=taken.len()).find(|slot| !taken.contains(slot));
  *slots.entry(profile.clone()).or_insert(free.unwrap_or_default())
}

fn options(environment: &ICoreWebView2Environment10, profile: &Profile) -> Result<ICoreWebView2ControllerOptions> {
  let slot = HOST.with_borrow_mut(|host| {
    let slots = &mut host.as_mut().filter(|_| !profile.is_kept())?.slots;
    Some(slot(slots, profile))
  });
  // One name is one profile, whichever kind it was first.
  let kind = match slot {
    None => "k".to_owned(),
    Some(0) => "t".to_owned(),
    Some(slot) => format!("t{slot}"),
  };
  unsafe {
    let options = environment.CreateCoreWebView2ControllerOptions()?;
    options.SetProfileName(&HSTRING::from(format!("{kind}-{}", profile.name())))?;
    options.SetIsInPrivateModeEnabled(!profile.is_kept())?;
    Ok(options)
  }
}

/// Makes a page's controller in `profile`, or says why there is none.
pub(super) fn controller(
  profile: &Profile,
  made: impl FnOnce(std::result::Result<ICoreWebView2CompositionController, String>) + 'static,
) {
  let host = HOST.with_borrow(|host| {
    let host = host.as_ref()?;
    Some((
      host
        .environment
        .clone()
        .ok_or_else(|| host.failed.clone().unwrap_or_default()),
      host.window,
    ))
  });
  let (environment, window) = match host {
    Some((Ok(environment), window)) => (environment, window),
    Some((Err(why), _)) => return made(Err(why)),
    None => return made(Err("the browser ended".into())),
  };
  let made = std::rc::Rc::new(std::cell::Cell::new(Some(made)));
  let told = std::rc::Rc::clone(&made);
  let tell = move |result: Result<ICoreWebView2CompositionController>| {
    MAKING.set(MAKING.get() - 1);
    // The browser was ended meanwhile, and would live on with this page.
    if ENDING.get() {
      if let Some(late) = result.ok().and_then(|late| late.cast().ok()) {
        close_later(late, ());
      }
      quit_when_none_is_made();
      return;
    }
    if let Some(made) = told.take() {
      made(result.map_err(|error| error.message()));
    }
  };
  MAKING.set(MAKING.get() + 1);
  if let Err(error) = ask(&environment, window, profile, tell) {
    MAKING.set(MAKING.get() - 1);
    if let Some(made) = made.take() {
      made(Err(error.message()));
    }
  }
}

fn ask(
  environment: &ICoreWebView2Environment3,
  window: HWND,
  profile: &Profile,
  tell: impl FnOnce(Result<ICoreWebView2CompositionController>) + 'static,
) -> Result<()> {
  let environment: ICoreWebView2Environment10 = environment.cast()?;
  let options = options(&environment, profile)?;
  let made = CreateCoreWebView2CompositionControllerCompletedHandler::create(Box::new(move |result, controller| {
    tell(result.and_then(|()| controller.ok_or_else(Error::empty)));
    Ok(())
  }));
  unsafe { environment.CreateCoreWebView2CompositionControllerWithOptions(window, &options, &made) }
}

/// Has a view that is no page's answer what it owes where its browser falls.
pub(super) fn answers(view: &ICoreWebView2, fallen: impl Fn() + 'static) -> Result<()> {
  let whose = asked::of(view);
  fall::hear(view, move |fall| {
    if let Fall::Ended(Crash {
      of: Part::Browser | Part::Page,
      ..
    }) = fall
    {
      asked::crashed(whose);
      fallen();
    }
  })
}

/// With a profile's last page WebView2 forgets what is not on the disk: a temporary profile, the cookies of the
/// session. So an empty page is kept open for it.
pub(super) fn anchor(profile: &Profile, then: impl FnOnce() + 'static) {
  let needed = HOST.with_borrow(|host| {
    host
      .as_ref()
      .is_some_and(|host| !host.anchors.contains_key(profile) && !host.pages.values().any(|page| page.is_of(profile)))
  });
  if !needed {
    return then();
  }
  let of = profile.clone();
  controller(profile, move |made| {
    if let Some(controller) = made.ok().and_then(|made| made.cast::<ICoreWebView2Controller>().ok()) {
      let falls = of.clone();
      let _ = unsafe { controller.CoreWebView2() }.and_then(|view| {
        answers(&view, move || {
          let fallen = HOST.with_borrow_mut(|host| host.as_mut()?.anchors.remove(&falls));
          if let Some(fallen) = fallen {
            close_later(fallen, ());
          }
        })
      });
      let spare = HOST.with_borrow_mut(|host| match host {
        // Of two made at once the first stays: it may be asked something by now.
        Some(host) if !host.anchors.contains_key(&of) => host.anchors.insert(of, controller),
        _ => Some(controller),
      });
      if let Some(spare) = spare {
        close_later(spare, ());
      }
    }
    then();
  });
}

impl Host {
  /// Whether the profile was forgotten, and no page has it.
  pub(crate) fn is_over(profile: &Profile) -> bool {
    HOST.with_borrow(|host| {
      host.as_ref().is_some_and(|host| {
        let has = host.plans.values().any(|plan| plan.of.options.profile == *profile);
        !has && host.lives.is_over(profile)
      })
    })
  }

  /// Ends a profile that was forgotten, unless a page has it still.
  pub(crate) fn let_go(profile: Profile) {
    let was_made = HOST.with_borrow(|host| host.as_ref().is_some_and(|host| host.slots.contains_key(&profile)));
    if !was_made || !Self::is_over(&profile) {
      return;
    }
    let (told, cleared) = pending();
    // Opened again as its last page closes, WebView2 has it as it was.
    data::clear(&profile, &[Data::All], None, told);
    cleared.then(move |said| {
      let anchor = HOST.with_borrow_mut(|host| host.as_mut()?.anchors.remove(&profile));
      if let Some(anchor) = anchor {
        if let Ok(view) = unsafe { anchor.CoreWebView2() } {
          asked::refuse(asked::of(&view), &crate::Error::Gone);
        }
        close_later(anchor, ());
      }
      if said.is_ok() {
        turns::after(GONE, move || {
          HOST.with_borrow_mut(|host| host.as_mut()?.slots.remove(&profile));
        });
      }
    });
  }
}

thread_local! {
  static MAKING: Cell<usize> = const { Cell::new(0) };
  static ENDING: Cell<bool> = const { Cell::new(false) };
  static CLOSING: RefCell<Vec<(ICoreWebView2Controller, Box<dyn Any>)>> = const { RefCell::new(Vec::new()) };
}

/// A controller closed in a call of its own handlers takes the program down. `with` is let go of after it.
pub(super) fn close_later(controller: ICoreWebView2Controller, with: impl Any) {
  CLOSING.with_borrow_mut(|closing| closing.push((controller, Box::new(with))));
  let close = DispatcherQueueHandler::new(|| {
    for (controller, with) in CLOSING.take() {
      let _ = unsafe { controller.Close() };
      drop(with);
    }
    Ok(())
  });
  let _ = DispatcherQueue::GetForCurrentThread().and_then(|queue| queue.TryEnqueue(&close));
}

/// Ends the thread's loop, after the pages still being made.
pub(super) fn end() {
  ENDING.set(true);
  quit_when_none_is_made();
}

pub(super) fn makes_none() -> bool {
  MAKING.get() == 0
}

fn quit_when_none_is_made() {
  if makes_none() {
    // After what is in the queue: a page to be closed.
    let quit = DispatcherQueueHandler::new(|| {
      turns::end();
      unsafe { PostQuitMessage(0) };
      Ok(())
    });
    let _ = DispatcherQueue::GetForCurrentThread().and_then(|queue| queue.TryEnqueue(&quit));
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_profile_takes_the_place_of_one_that_is_gone() {
    let [one, two, three] = ["agent", "other", "third"].map(Profile::temporary);
    let mut slots = Slots::new();
    assert_eq!([&one, &two, &one].map(|of| slot(&mut slots, of)), [0, 0, 0]);
    slots.remove(&one);
    assert_eq!([&three, &one].map(|of| slot(&mut slots, of)), [0, 0]);
  }
}

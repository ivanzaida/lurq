use std::{
  cell::{Cell, RefCell},
  path::PathBuf,
  rc::Rc,
  sync::{Arc, Mutex},
};

use webview2_com::{
  DownloadStartingEventHandler, Microsoft::Web::WebView2::Win32::*, NavigationStartingEventHandler,
  NewWindowRequestedEventHandler, PermissionRequestedEventHandler,
};
use windows::core::{HSTRING, Interface, Result};

use super::{
  hosted::{OnEvent, text},
  later::Later,
};
use crate::{
  OnRequest, Opens, PageEvent, Permission, Profile, Reply, Request,
  kept::{Kept, asker, awaited, reply},
};

fn permission(kind: COREWEBVIEW2_PERMISSION_KIND) -> Permission {
  match kind {
    COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => Permission::Microphone,
    COREWEBVIEW2_PERMISSION_KIND_CAMERA => Permission::Camera,
    COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => Permission::Location,
    COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => Permission::Notifications,
    COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS => Permission::Sensors,
    COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => Permission::ReadClipboard,
    COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => Permission::ManyDownloads,
    COREWEBVIEW2_PERMISSION_KIND_FILE_READ_WRITE => Permission::Files,
    COREWEBVIEW2_PERMISSION_KIND_AUTOPLAY => Permission::Autoplay,
    COREWEBVIEW2_PERMISSION_KIND_LOCAL_FONTS => Permission::LocalFonts,
    COREWEBVIEW2_PERMISSION_KIND_MIDI_SYSTEM_EXCLUSIVE_MESSAGES => Permission::Midi,
    COREWEBVIEW2_PERMISSION_KIND_WINDOW_MANAGEMENT => Permission::WindowManagement,
    _ => Permission::Other,
  }
}

/// Where the page is sent for what it asked itself, once the app has answered: WebView2 takes all that an app sends it
/// to for a person's doing.
struct Sent {
  address: String,
  by_person: bool,
  /// The app was asked of this very way, and is not asked again.
  is_allowed: bool,
}

type Sends = Rc<RefCell<Option<Sent>>>;

fn send(page: &ICoreWebView2, sends: &Sends, sent: Sent) {
  let there = HSTRING::from(&sent.address);
  *sends.borrow_mut() = Some(sent);
  let _ = unsafe { page.Navigate(&there) };
}

pub(super) fn ask(
  id: u64,
  view: &ICoreWebView2,
  profile: &Profile,
  on_request: &OnRequest,
  on_event: &OnEvent,
) -> Result<()> {
  let sends = Sends::default();
  navigations(id, view, on_request, on_event, &sends)?;
  windows(id, view, profile, on_request, &sends)?;
  permissions(id, view, on_request)?;
  downloads(id, view, on_request)
}

fn size(wanted: &ICoreWebView2NewWindowRequestedEventArgs) -> Option<(u32, u32)> {
  let (mut has, mut width, mut height) = Default::default();
  unsafe {
    let features = wanted.WindowFeatures().ok()?;
    features.HasSize(&mut has).ok()?;
    features.Width(&mut width).ok()?;
    features.Height(&mut height).ok()?;
  }
  has.as_bool().then_some((width, height))
}

fn windows(id: u64, view: &ICoreWebView2, profile: &Profile, on_request: &OnRequest, sends: &Sends) -> Result<()> {
  let (on, page, profile, sends) = (asker(on_request), view.clone(), profile.clone(), Rc::clone(sends));
  let handler = NewWindowRequestedEventHandler::create(Box::new(move |_, wanted| {
    let Some(wanted) = wanted else { return Ok(()) };
    let mut by_person = Default::default();
    unsafe {
      // Else WebView2 opens a window of its own where the answer gives none.
      wanted.SetHandled(true)?;
      wanted.IsUserInitiated(&mut by_person)?;
      let by_person = by_person.as_bool();
      let address = text(|out| wanted.Uri(out)).unwrap_or_default();
      let (page, sends, profile, size) = (page.clone(), Rc::clone(&sends), profile.clone(), size(&wanted));
      let here = Sent {
        address: address.clone(),
        by_person,
        is_allowed: false,
      };
      let later = Later(wanted.GetDeferral()?);
      let reply = awaited(id, move |opens: Option<Opens>| match opens {
        Some(Opens::Here) => send(&page, &sends, here),
        Some(Opens::In(new)) => {
          // Held for the new page to be made: let go of with it where it is not.
          if let Ok(kept) = Kept::new(id, (wanted, later)) {
            new.with(move |new| {
              if let Some((wanted, _later)) = kept.take()
                && new.is_of(&profile)
              {
                let _ = wanted.SetNewWindow(&new.view);
              }
            });
          }
        }
        None => {}
      })?;
      on(Request::Window {
        address,
        size,
        by_person,
        reply,
      });
    }
    Ok(())
  }));
  let mut token = 0;
  unsafe { view.add_NewWindowRequested(&handler, &mut token) }
}

fn permissions(id: u64, view: &ICoreWebView2, on_request: &OnRequest) -> Result<()> {
  let on = asker(on_request);
  let handler = PermissionRequestedEventHandler::create(Box::new(move |_, wanted| {
    let Some(wanted) = wanted else { return Ok(()) };
    let mut kind = COREWEBVIEW2_PERMISSION_KIND::default();
    unsafe {
      wanted.PermissionKind(&mut kind)?;
      // Otherwise the profile remembers the answer, and the app is not asked again.
      if let Ok(wanted) = wanted.cast::<ICoreWebView2PermissionRequestedEventArgs3>() {
        wanted.SetSavesInProfile(false)?;
      }
      let site = text(|out| wanted.Uri(out)).unwrap_or_default();
      let later = Later(wanted.GetDeferral()?);
      let reply = reply(id, move |allowed: Option<()>| {
        let _later = later;
        let _ = wanted.SetState(match allowed {
          Some(()) => COREWEBVIEW2_PERMISSION_STATE_ALLOW,
          None => COREWEBVIEW2_PERMISSION_STATE_DENY,
        });
      })?;
      let what = permission(kind);
      on(Request::Permission { site, what, reply });
    }
    Ok(())
  }));
  let mut token = 0;
  unsafe { view.add_PermissionRequested(&handler, &mut token) }
}

fn downloads(id: u64, view: &ICoreWebView2, on_request: &OnRequest) -> Result<()> {
  let on = asker(on_request);
  let handler = DownloadStartingEventHandler::create(Box::new(move |_, wanted| {
    let Some(wanted) = wanted else { return Ok(()) };
    let mut size = -1;
    unsafe {
      // Its own list of downloads would open in a window of the system's.
      wanted.SetHandled(true)?;
      let file = wanted.DownloadOperation()?;
      file.TotalBytesToReceive(&mut size)?;
      let (address, suggested) = (text(|out| file.Uri(out)), text(|out| wanted.ResultFilePath(out)));
      let later = Later(wanted.GetDeferral()?);
      let reply = reply(id, move |path: Option<PathBuf>| {
        let _later = later;
        let _ = match path {
          Some(path) => wanted.SetResultFilePath(&HSTRING::from(path.as_path())),
          None => wanted.SetCancel(true),
        };
      })?;
      on(Request::Download {
        address: address.unwrap_or_default(),
        suggested: suggested.unwrap_or_default().into(),
        size: u64::try_from(size).ok(),
        reply,
      });
    }
    Ok(())
  }));
  let mut token = 0;
  unsafe {
    view
      .cast::<ICoreWebView2_4>()?
      .add_DownloadStarting(&handler, &mut token)
  }
}

/// WebView2 cannot hold a navigation, so one not answered at once is canceled, and begun again when it is allowed.
fn navigations(id: u64, view: &ICoreWebView2, on_request: &OnRequest, on_event: &OnEvent, sends: &Sends) -> Result<()> {
  let (on, say, page, sends) = (asker(on_request), Arc::clone(on_event), view.clone(), Rc::clone(sends));
  // The number of the last load the page was sent on, and whose doing it was: its redirects have the same number.
  let sent_on = Cell::new(None);
  let mut token = 0;
  let handler = NavigationStartingEventHandler::create(Box::new(move |_, going| {
    let Some(going) = going else { return Ok(()) };
    // One that would send a form again is begun anew, once the app has allowed that.
    let mut is_canceled = Default::default();
    unsafe { going.Cancel(&mut is_canceled)? };
    if is_canceled.as_bool() {
      return Ok(());
    }
    say(PageEvent::Loading(true));
    let address = unsafe { text(|out| going.Uri(out)) }.unwrap_or_default();
    let (mut load, mut by_person) = Default::default();
    unsafe {
      going.NavigationId(&mut load)?;
      going.IsUserInitiated(&mut by_person)?;
    }
    let sent = sends.borrow_mut().take_if(|sent| sent.address == address);
    if let Some(sent) = sent {
      sent_on.set(Some((load, sent.by_person)));
      if sent.is_allowed {
        return Ok(());
      }
    }
    let by_person = match sent_on.get() {
      Some((of, by_person)) if of == load => by_person,
      _ => by_person.as_bool(),
    };
    #[derive(PartialEq)]
    enum Said {
      Nothing,
      Yes,
      No,
      Late,
    }
    let said = Arc::new(Mutex::new(Said::Nothing));
    let (told, sends, page) = (Arc::clone(&said), Rc::clone(&sends), page.clone());
    let again = Sent {
      address: address.clone(),
      by_person,
      is_allowed: true,
    };
    let later = awaited(id, move |answer: Option<()>| {
      if answer.is_some() {
        send(&page, &sends, again);
      }
    })?;
    let reply = Reply::new(move |answer: Option<()>| {
      let mut said = told.lock().unwrap();
      if *said == Said::Late {
        match answer {
          Some(()) => later.allow(),
          None => later.refuse(),
        }
      } else {
        *said = if answer.is_some() { Said::Yes } else { Said::No };
      }
    });
    on(Request::Navigate {
      address,
      by_person,
      reply,
    });
    let mut said = said.lock().unwrap();
    match *said {
      Said::Yes => Ok(()),
      Said::No => unsafe { going.SetCancel(true) },
      Said::Nothing | Said::Late => {
        *said = Said::Late;
        unsafe { going.SetCancel(true) }
      }
    }
  }));
  unsafe { view.add_NavigationStarting(&handler, &mut token) }
}

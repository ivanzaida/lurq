//! What a page wants beside going somewhere: `asks.rs` has the rest.

use std::{path::PathBuf, rc::Rc};

use block2::RcBlock;
use objc2::rc::Retained;
use objc2_app_kit::{NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::{
  NSArray, NSFileManager, NSSearchPathDirectory, NSSearchPathDomainMask, NSString, NSURL, NSURLResponse,
};
use objc2_web_kit::{
  WKDownload, WKFrameInfo, WKMediaCaptureType, WKOpenPanelParameters, WKPermissionDecision, WKSecurityOrigin,
};

use super::{Host, asks::address, hosted::Hosted};
use crate::{
  Dialog, Permission, Request,
  kept::{asker, awaited, reply},
};

fn ask(page: &Hosted, request: Request) {
  asker(&page.plan.of.options.on_request)(request);
}

fn site(of: &WKSecurityOrigin) -> String {
  // SAFETY: WebKit gives a whole origin.
  let (scheme, host, port) = unsafe { (of.protocol(), of.host(), of.port()) };
  match port {
    0 => format!("{scheme}://{host}/"),
    port => format!("{scheme}://{host}:{port}/"),
  }
}

fn address_of(frame: &WKFrameInfo) -> String {
  // SAFETY: WebKit gives a whole frame.
  address(unsafe { frame.request() }.URL().as_deref())
}

pub(super) fn dialog(
  page: Option<Rc<Hosted>>,
  kind: Dialog,
  text: &NSString,
  suggested: Option<&NSString>,
  by: &WKFrameInfo,
  answered: impl FnOnce(Option<String>) + 'static,
) {
  let Some(page) = page else { return answered(None) };
  if let Ok(reply) = awaited(page.id, answered) {
    ask(
      &page,
      Request::Dialog {
        address: address_of(by),
        kind,
        text: text.to_string(),
        suggested: suggested.map(ToString::to_string).unwrap_or_default(),
        reply,
      },
    );
  }
}

/// Asks for one after another, and answers once all are allowed or one is not.
fn permissions(id: u64, site: String, mut what: Vec<Permission>, answered: impl FnOnce(bool) + 'static) {
  let (Some(next), Some(page)) = (what.pop(), Host::page(id)) else {
    return answered(what.is_empty() && Host::page(id).is_some());
  };
  let of = site.clone();
  let reply = reply(id, move |allowed: Option<()>| match allowed {
    Some(()) => permissions(id, of, what, answered),
    None => answered(false),
  });
  if let Ok(reply) = reply {
    ask(
      &page,
      Request::Permission {
        site,
        what: next,
        reply,
      },
    );
  }
}

type Decide = RcBlock<dyn Fn(WKPermissionDecision)>;

fn decided(decide: &Decide, allowed: bool) {
  decide.call((match allowed {
    true => WKPermissionDecision::Grant,
    false => WKPermissionDecision::Deny,
  },));
}

pub(super) fn captures(page: Option<Rc<Hosted>>, of: &WKSecurityOrigin, what: WKMediaCaptureType, decide: Decide) {
  let Some(page) = page else {
    return decided(&decide, false);
  };
  let what = match what {
    WKMediaCaptureType::Camera => vec![Permission::Camera],
    WKMediaCaptureType::Microphone => vec![Permission::Microphone],
    _ => vec![Permission::Microphone, Permission::Camera],
  };
  permissions(page.id, site(of), what, move |allowed| decided(&decide, allowed));
}

pub(super) fn senses(page: Option<Rc<Hosted>>, of: &WKSecurityOrigin, decide: Decide) {
  let Some(page) = page else {
    return decided(&decide, false);
  };
  permissions(page.id, site(of), vec![Permission::Sensors], move |allowed| {
    decided(&decide, allowed)
  });
}

/// WebKit would show a menu of the system's, for the person to press before a page reads.
pub(super) fn reads_clipboard(page: &Hosted, address: &str, answered: impl FnOnce(Option<String>) + 'static) {
  permissions(
    page.id,
    super::asks::site(address),
    vec![Permission::ReadClipboard],
    move |allowed| {
      // SAFETY: the name is AppKit's own.
      let text = || NSPasteboard::generalPasteboard().stringForType(unsafe { NSPasteboardTypeString });
      answered(allowed.then(|| text().map(|text| text.to_string()).unwrap_or_default()));
    },
  );
}

pub(super) fn files(
  page: Option<Rc<Hosted>>,
  how: &WKOpenPanelParameters,
  by: &WKFrameInfo,
  chosen: RcBlock<dyn Fn(*mut NSArray<NSURL>)>,
) {
  let none = std::ptr::null_mut();
  let Some(page) = page else { return chosen.call((none,)) };
  let accepts = page.accepts.take();
  let answered = move |files: Option<Vec<PathBuf>>| {
    let files = files.map(|files| {
      let files: Vec<_> = files.iter().filter_map(NSURL::from_file_path).collect();
      NSArray::from_retained_slice(&files)
    });
    chosen.call((files.map_or(none, Retained::autorelease_ptr),));
  };
  if let Ok(reply) = reply(page.id, answered) {
    // SAFETY: WebKit gives whole parameters.
    let (many, folder) = unsafe { (how.allowsMultipleSelection(), how.allowsDirectories()) };
    let accepts = accepts.split(',').map(str::trim).filter(|kind| !kind.is_empty());
    let request = Request::Files {
      address: address_of(by),
      accepts: accepts.map(str::to_owned).collect(),
      many,
      folder,
      reply,
    };
    ask(&page, request);
  }
}

fn downloads() -> PathBuf {
  let all = NSFileManager::defaultManager().URLsForDirectory_inDomains(
    NSSearchPathDirectory::DownloadsDirectory,
    NSSearchPathDomainMask::UserDomainMask,
  );
  all
    .firstObject()
    .and_then(|folder| folder.to_file_path())
    .unwrap_or_default()
}

pub(super) fn download(
  page: &Hosted,
  file: &WKDownload,
  response: &NSURLResponse,
  name: &str,
  decide: RcBlock<dyn Fn(*mut NSURL)>,
) {
  // SAFETY: WebKit gives a whole download.
  let asked = unsafe { file.originalRequest() }.and_then(|request| request.URL());
  let answered = move |path: Option<PathBuf>| {
    let there = path.and_then(|path| {
      // WebKit writes over nothing, and it is for the app to say where.
      if path.is_file() {
        let _ = std::fs::remove_file(&path);
      }
      NSURL::from_file_path(&path)
    });
    decide.call((there.map_or(std::ptr::null_mut(), Retained::autorelease_ptr),));
  };
  if let Ok(reply) = reply(page.id, answered) {
    let request = Request::Download {
      address: address(response.URL().or(asked).as_deref()),
      suggested: downloads().join(name),
      size: u64::try_from(response.expectedContentLength()).ok(),
      reply,
    };
    ask(page, request);
  }
}

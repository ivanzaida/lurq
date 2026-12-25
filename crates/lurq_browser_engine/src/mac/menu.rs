//! The menu of the right button. WebKit draws its own and tells an app nothing of it, so its commands are written here,
//! by the names that WebView2 has for them.

use std::rc::Rc;

use objc2::{
  runtime::{AnyObject, Sel},
  sel,
};
use objc2_app_kit::{NSApplication, NSPasteboard, NSPasteboardTypeString};
use objc2_foundation::{NSString, NSURLRequest};
use objc2_web_kit::WKDownload;
use serde_json::{Value, json};

use super::{Way, asks, hosted::Hosted, world};
use crate::{
  MenuFor, MenuItem, MenuKind, Request,
  kept::{asker, reply},
};

const COMMANDS: [&str; 16] = [
  "",
  "openLinkInNewWindow",
  "saveLinkAs",
  "copyLinkLocation",
  "saveImageAs",
  "copyImageLocation",
  "undo",
  "redo",
  "cut",
  "copy",
  "paste",
  "pasteAndMatchStyle",
  "selectAll",
  "back",
  "forward",
  "reload",
];

/// What the view does with what is chosen in it.
fn edits(name: &str) -> Option<Sel> {
  Some(match name {
    "undo" => sel!(undo:),
    "redo" => sel!(redo:),
    "cut" => sel!(cut:),
    "copy" => sel!(copy:),
    "paste" => sel!(paste:),
    "pasteAndMatchStyle" => sel!(pasteAsPlainText:),
    "selectAll" => sel!(selectAll:),
    _ => return None,
  })
}

fn items(of: &MenuFor, is_image: bool, back: bool, forward: bool) -> Vec<MenuItem> {
  let has = of.selection.is_some();
  let groups: [&[(&str, bool)]; 5] = [
    match of.link {
      Some(_) => &[
        ("openLinkInNewWindow", true),
        ("saveLinkAs", true),
        ("copyLinkLocation", true),
      ],
      None => &[],
    },
    match (&of.source, is_image) {
      (Some(_), true) => &[("saveImageAs", true), ("copyImageLocation", true)],
      _ => &[],
    },
    match of.editable {
      true => &[("undo", true), ("redo", true)],
      false => &[],
    },
    match (of.editable, has) {
      (true, _) => &[
        ("cut", has),
        ("copy", has),
        ("paste", true),
        ("pasteAndMatchStyle", true),
        ("selectAll", true),
      ],
      (false, true) => &[("copy", true)],
      _ => &[],
    },
    match of.link.is_none() && of.source.is_none() && !of.editable && !has {
      true => &[("back", back), ("forward", forward), ("reload", true)],
      false => &[],
    },
  ];
  let item = |name: &str, enabled, kind| MenuItem {
    id: COMMANDS.iter().position(|of| *of == name).unwrap_or_default() as i32,
    name: name.to_owned(),
    label: String::new(),
    shortcut: String::new(),
    enabled,
    kind,
  };
  let mut items: Vec<MenuItem> = Vec::new();
  for group in groups.into_iter().filter(|group| !group.is_empty()) {
    if !items.is_empty() {
      items.push(item("", false, MenuKind::Separator));
    }
    items.extend(
      group
        .iter()
        .map(|(name, enabled)| item(name, *enabled, MenuKind::Command)),
    );
  }
  items
}

impl Hosted {
  pub(super) fn opens_menu(self: &Rc<Self>, said: &Value, at: [f64; 4]) {
    let some = |said: &Value| said.as_str().filter(|text| !text.is_empty()).map(str::to_owned);
    let of = MenuFor {
      at: (at[0].round() as i32, at[1].round() as i32),
      link: some(&said["link"]),
      source: some(&said["source"]),
      selection: some(&said["selection"]),
      editable: said["editable"] == true,
    };
    // SAFETY: called on the main thread.
    let (back, forward) = unsafe { (self.view.canGoBack(), self.view.canGoForward()) };
    let items = items(&of, said["image"] == true, back, forward);
    let (page, on) = (Rc::downgrade(self), of.clone());
    let reply = reply(self.id, move |chosen: Option<i32>| {
      let name = chosen.and_then(|chosen| COMMANDS.get(usize::try_from(chosen).ok()?));
      if let (Some(page), Some(name)) = (page.upgrade(), name) {
        page.commands(name, &on);
      }
    });
    if let Ok(reply) = reply {
      asker(&self.plan.of.options.on_request)(Request::Menu { of, items, reply });
    }
  }

  /// Has the view do what its menu and its keys do: whether it is such a command.
  pub(super) fn edits(&self, name: &str) -> bool {
    let Some(what) = edits(name) else { return false };
    let app = NSApplication::sharedApplication(super::mtm());
    let view: &AnyObject = &self.view;
    // SAFETY: every such command takes who sent it.
    unsafe { app.sendAction_to_from(what, Some(view), None) }
  }

  fn commands(self: &Rc<Self>, name: &str, of: &MenuFor) {
    if self.edits(name) {
      return;
    }
    let copy = |text: &Option<String>| {
      let board = NSPasteboard::generalPasteboard();
      board.clearContents();
      // SAFETY: the name is AppKit's own.
      board.setString_forType(&NSString::from_str(text.as_deref().unwrap_or_default()), unsafe {
        NSPasteboardTypeString
      });
    };
    match name {
      "back" => drop(self.act(Way::Back)),
      "forward" => drop(self.act(Way::Forward)),
      "reload" => drop(self.act(Way::Again)),
      "copyLinkLocation" => copy(&of.link),
      "copyImageLocation" => copy(&of.source),
      "saveLinkAs" => self.save(&of.link),
      "saveImageAs" => self.save(&of.source),
      "openLinkInNewWindow" => {
        let opens = format!("void open({}, '_blank', 'noopener')", json!(of.link));
        world::ask(&self.view, None, &opens, |_| {});
      }
      _ => {}
    }
  }

  fn save(&self, address: &Option<String>) {
    let Some(address) = address.as_deref().and_then(asks::url) else {
      return;
    };
    let ears = self.ears.clone();
    let begun = block2::RcBlock::new(move |file: std::ptr::NonNull<WKDownload>| {
      // SAFETY: WebKit gives a download that has just begun.
      ears.takes(unsafe { file.as_ref() });
    });
    // SAFETY: as above.
    unsafe {
      self
        .view
        .startDownloadUsingRequest_completionHandler(&NSURLRequest::requestWithURL(&address), &begun);
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn names(of: MenuFor, is_image: bool) -> String {
    let items = items(&of, is_image, true, false);
    assert!(items.iter().all(|item| COMMANDS[item.id as usize] == item.name));
    let name = |item: &MenuItem| match (item.kind == MenuKind::Separator, item.enabled) {
      (true, _) => "|".to_owned(),
      (_, true) => item.name.clone(),
      (_, false) => format!("({})", item.name),
    };
    items.iter().map(name).collect::<Vec<_>>().join(" ")
  }

  #[test]
  fn a_menu_is_of_what_is_under_the_pointer() {
    assert_eq!(names(MenuFor::default(), false), "back (forward) reload");
    let link = MenuFor {
      link: Some("http://a.test/".into()),
      source: Some("http://a.test/a.png".into()),
      ..Default::default()
    };
    assert_eq!(
      names(link, true),
      "openLinkInNewWindow saveLinkAs copyLinkLocation | saveImageAs copyImageLocation"
    );
    let field = MenuFor {
      editable: true,
      ..Default::default()
    };
    assert_eq!(
      names(field, false),
      "undo redo | (cut) (copy) paste pasteAndMatchStyle selectAll"
    );
  }
}

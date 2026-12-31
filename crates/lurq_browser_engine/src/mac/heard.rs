//! What the script of ours in each frame tells (`js/own.js`).

use std::rc::Rc;

use objc2::Message;
use objc2_web_kit::WKFrameInfo;
use serde_json::{Value, json};

use super::{hosted::Hosted, wants, world};
use crate::{PageEvent, fields, kept::asker};

/// The numbers Windows has for its cursors (`IDC_*`), by the names CSS has.
fn cursor(name: &str) -> u32 {
  match name {
    "none" => 0,
    "text" | "vertical-text" => 32513,
    "wait" => 32514,
    "crosshair" | "cell" => 32515,
    "nwse-resize" | "nw-resize" | "se-resize" => 32642,
    "nesw-resize" | "ne-resize" | "sw-resize" => 32643,
    "ew-resize" | "e-resize" | "w-resize" | "col-resize" => 32644,
    "ns-resize" | "n-resize" | "s-resize" | "row-resize" => 32645,
    "move" | "all-scroll" | "grab" | "grabbing" => 32646,
    "not-allowed" | "no-drop" => 32648,
    "pointer" => 32649,
    "progress" => 32650,
    "help" => 32651,
    _ => 32512,
  }
}

impl Hosted {
  pub(super) fn hear(self: &Rc<Self>, frame: &WKFrameInfo, text: &str) {
    let Ok(said) = serde_json::from_str::<Value>(text) else {
      return;
    };
    let of = said["of"].as_str().unwrap_or_default();
    let Some((what, given)) = said
      .as_object()
      .and_then(|said| said.iter().find(|(name, _)| *name != "of" && *name != "box"))
    else {
      return;
    };
    self.alive.answers();
    match what.as_str() {
      "here" => {
        self.frames.borrow_mut().insert(of.to_owned(), frame.retain());
        // SAFETY: WebKit gives a whole frame.
        if unsafe { frame.isMainFrame() } {
          self.begins();
        }
      }
      "gone" => {
        self.frames.borrow_mut().remove(of);
        self.traffic.is_gone(of);
      }
      "cursor" => {
        let cursor = cursor(given.as_str().unwrap_or_default());
        if self.cursor.replace(Some(cursor)) != Some(cursor) {
          self.plan.say(PageEvent::Cursor(cursor));
        }
      }
      "ask" => self.asks_field(frame, given, self.place(&said["box"])),
      "menu" => self.opens_menu(given, self.place(&said["box"])),
      "file" => *self.accepts.borrow_mut() = given.as_str().unwrap_or_default().to_owned(),
      "key" => self.key_came(),
      "pressed" => self.press_came(),
      "command" => {
        self.shortcut(given[0].as_str().unwrap_or_default(), given[1] == true);
        self.key_came();
      }
      "full" => self.plan.say(PageEvent::FullScreen(given == true)),
      "clip" => self.reads(frame, given.clone()),
      "secret" => {
        self.plan.of.secrets.hear(given);
      }
      "cdp" => self.keeps(of, given),
      _ => {}
    }
  }

  /// From CSS pixels of the page to physical ones.
  fn place(&self, said: &Value) -> [f64; 4] {
    [0, 1, 2, 3].map(|side| said[side].as_f64().unwrap_or_default() * self.scale.get())
  }

  fn asks_field(self: &Rc<Self>, frame: &WKFrameInfo, said: &Value, at: [f64; 4]) {
    let (page, frame, number) = (Rc::downgrade(self), frame.retain(), said["number"].clone());
    let request = fields::request(self.id, said, at, move |answer| {
      if let Some(page) = page.upgrade() {
        world::ask(
          &page.view,
          Some(&frame),
          &format!("void lurqGive({number}, {answer})"),
          |_| {},
        );
      }
    });
    if let Some(request) = request {
      asker(&self.plan.of.options.on_request)(request);
    }
  }

  fn reads(self: &Rc<Self>, frame: &WKFrameInfo, number: Value) {
    let (page, by) = (Rc::downgrade(self), frame.retain());
    // SAFETY: WebKit gives a whole frame.
    let address = super::asks::address(unsafe { frame.request() }.URL().as_deref());
    wants::reads_clipboard(self, &address, move |text| {
      if let Some(page) = page.upgrade() {
        page.tell(Some(&by), "clip", &json!({ "number": number, "text": text }));
      }
    });
  }

  fn keeps(&self, frame: &str, said: &Value) {
    let journal = &self.plan.of.journal;
    let options = journal.options();
    for told in said.as_array().into_iter().flatten() {
      let event = told[0].as_str().unwrap_or_default();
      self.traffic.hear(event, frame, &told[1]);
      let is_kept = match event.split_once('.').map(|(of, _)| of) {
        Some("Network") => options.network,
        Some("Runtime" | "Log") => options.console || options.errors,
        _ => false,
      };
      if is_kept {
        let mut said = told[1].clone();
        let of = said["response"]["url"]
          .as_str()
          .and_then(|address| self.answers.borrow().get(address).copied());
        if let Some(status) = of.filter(|_| said["response"]["status"] == 0) {
          said["response"]["status"] = status.into();
        }
        journal.hear(event, frame, &said);
      }
    }
  }
}

//! What a page asks of the network, and how often its document changes.

use std::{
  cell::{Cell, RefCell},
  collections::HashSet,
  rc::Rc,
};

use serde_json::{Value, json};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;

use super::{
  fields::world,
  hosted::Hosted,
  sessions::{ask, call, hear},
  turns,
};
use crate::settling::{STIRS, Sent};

/// What stays open for as long as the page does.
const ENDLESS: [&str; 4] = ["EventSource", "WebSocket", "Media", "Ping"];

/// The requests under way, once someone asked.
#[derive(Default)]
pub(crate) struct Traffic {
  is_watched: Cell<bool>,
  sent: Rc<RefCell<HashSet<Sent>>>,
}

impl Traffic {
  /// Those under way now.
  fn watch(&self, view: &ICoreWebView2, is_told: bool) -> HashSet<Sent> {
    if !self.is_watched.replace(true) {
      let key = |session: &str, said: &Value| {
        (
          session.to_owned(),
          said["requestId"].as_str().unwrap_or_default().to_owned(),
        )
      };
      let sent = Rc::clone(&self.sent);
      let _ = hear(view, "Network.requestWillBeSent", move |_, session, said| {
        if !ENDLESS.contains(&said["type"].as_str().unwrap_or_default()) {
          sent.borrow_mut().insert(key(session, &said));
        }
      });
      for over in ["Network.loadingFinished", "Network.loadingFailed"] {
        let sent = Rc::clone(&self.sent);
        let _ = hear(view, over, move |_, session, said| {
          sent.borrow_mut().remove(&key(session, &said));
        });
      }
      // The journal has the browser tell of them already, and keep what they brought.
      if !is_told {
        let little = json!({ "maxTotalBufferSize": 0, "maxResourceBufferSize": 0 });
        call(view, "", "Network.enable", &little, |_| {});
        let _ = hear(view, "Target.attachedToTarget", move |view, _, said| {
          if let Some(session) = said["sessionId"].as_str() {
            call(view, session, "Network.enable", &little, |_| {});
          }
        });
      }
    }
    self.sent.borrow().clone()
  }
}

async fn stirs(view: &ICoreWebView2) -> Option<(String, bool)> {
  let tree = ask(view, "", "Page.getFrameTree", &json!({})).await.ok()?;
  let context = world(view, "", tree["frameTree"]["frame"]["id"].as_str()?).await?;
  let look = json!({ "expression": STIRS, "contextId": context, "returnByValue": true });
  let said = ask(view, "", "Runtime.evaluate", &look).await.ok()?;
  let said = &said["result"]["value"];
  Some((said[0].as_str()?.to_owned(), said[1].as_bool()?))
}

impl Hosted {
  /// The requests that are none of what is done next.
  pub(crate) fn watch(&self) -> HashSet<Sent> {
    self.traffic.watch(&self.view, self.plan.of.options.journal.network)
  }

  pub(crate) fn sends_since(&self, before: &HashSet<Sent>) -> bool {
    self.traffic.sent.borrow().iter().any(|sent| !before.contains(sent))
  }

  /// Which document it is with how often it changed, and whether it is all there.
  pub(crate) fn stirs(&self, answered: impl FnOnce(Option<(String, bool)>) + 'static) {
    let view = self.view.clone();
    turns::spawn(async move { answered(stirs(&view).await) });
  }
}

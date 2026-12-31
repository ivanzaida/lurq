//! What the fields for passwords and codes hold, in each frame of a page (`js/secrets.js`).

use std::{cell::RefCell, collections::BTreeSet, rc::Rc};

use serde_json::{Value, json};
use webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2;
use windows::core::Result;

use super::{
  fields::{WORLD, world},
  hosted::Hosted,
  sessions::{Call, ask, call, hear},
  turns,
};
use crate::{
  Error,
  pending::Promise,
  secrets::{Held, Secrets, WATCHES},
};

const TELL: &str = "lurqSecret";

/// Of the frames of other sites.
#[derive(Clone, Default)]
pub(super) struct Sessions(Rc<RefCell<BTreeSet<String>>>);

pub(super) fn watch(view: &ICoreWebView2, sessions: &Sessions, secrets: &Secrets) -> Result<Vec<Call>> {
  let text = |value: &Value| value.as_str().unwrap_or_default().to_owned();
  let known = sessions.clone();
  hear(view, "Target.attachedToTarget", move |view, _, said| {
    if said["targetInfo"]["type"] == "iframe" {
      let session = text(&said["sessionId"]);
      known.0.borrow_mut().insert(session.clone());
      turns::spawn(listen(view.clone(), session, text(&said["targetInfo"]["targetId"])));
    }
  })?;
  let known = sessions.clone();
  hear(view, "Target.detachedFromTarget", move |_, _, said| {
    known.0.borrow_mut().remove(&text(&said["sessionId"]));
  })?;
  for event in ["Page.frameNavigated", "Page.frameAttached"] {
    hear(view, event, move |view, session, said| {
      let frame = said["frame"]["id"].as_str().or(said["frameId"].as_str());
      let frame = frame.unwrap_or_default().to_owned();
      turns::spawn(listen(view.clone(), session.to_owned(), frame));
    })?;
  }
  let secrets = secrets.clone();
  hear(view, "Runtime.bindingCalled", move |_, _, said| {
    let told = said["payload"].as_str().filter(|_| said["name"] == TELL);
    if let Some(told) = told.and_then(|told| serde_json::from_str(told).ok()) {
      secrets.hear(&told);
    }
  })?;
  let script = json!({ "source": WATCHES, "worldName": WORLD, "runImmediately": true });
  Ok(vec![
    ("Page.enable", json!({})),
    ("Page.addScriptToEvaluateOnNewDocument", script),
  ])
}

async fn listen(view: ICoreWebView2, session: String, frame: String) {
  let Some(context) = world(&view, &session, &frame).await else {
    return;
  };
  let bind = json!({ "name": TELL, "executionContextId": context });
  let late = json!({ "expression": "globalThis.lurqSecretsLate?.()", "contextId": context });
  let _ = ask(&view, &session, "Runtime.addBinding", &bind).await;
  call(&view, &session, "Runtime.evaluate", &late, |_| {});
}

fn frames_of(tree: &Value) -> Vec<String> {
  let own = tree["frame"]["id"].as_str().map(str::to_owned);
  let within = tree["childFrames"].as_array().into_iter().flatten();
  own.into_iter().chain(within.flat_map(frames_of)).collect()
}

/// A document in our world: its session, and its number there.
struct Document(String, Value);

impl Document {
  /// `None` where it is there no more.
  async fn ask(&self, view: &ICoreWebView2, asked: &str, by_value: bool) -> Option<Value> {
    let how = json!({ "expression": asked, "contextId": self.1, "returnByValue": by_value });
    ask(view, &self.0, "Runtime.evaluate", &how).await.ok()
  }

  /// The node of a field, by its number in the script.
  async fn node(&self, view: &ICoreWebView2, number: &Value) -> Option<u64> {
    let found = self.ask(view, &format!("lurqField({number})"), false).await?;
    let of = json!({ "objectId": found["result"]["objectId"] });
    let said = ask(view, &self.0, "DOM.describeNode", &of).await.ok()?;
    said["node"]["backendNodeId"].as_u64()
  }
}

async fn documents(view: &ICoreWebView2, sessions: &Sessions) -> std::result::Result<Vec<Document>, Error> {
  let others: Vec<_> = sessions.0.borrow().iter().cloned().collect();
  let mut all = Vec::new();
  for session in std::iter::once(String::new()).chain(others) {
    let tree = match ask(view, &session, "Page.getFrameTree", &json!({})).await {
      Ok(tree) => tree,
      Err(error) if session.is_empty() => return Err(error),
      Err(_) => continue,
    };
    for frame in frames_of(&tree["frameTree"]) {
      match world(view, &session, &frame).await {
        Some(context) => all.push(Document(session.clone(), context)),
        // The page's own document comes first. A frame may be gone since.
        None if all.is_empty() => return Err(silent()),
        None => {}
      }
    }
  }
  Ok(all)
}

fn silent() -> Error {
  Error::Refused("the page does not say what its fields hold".into())
}

async fn held(
  view: ICoreWebView2,
  sessions: Sessions,
  secrets: Secrets,
  whole: Option<bool>,
) -> std::result::Result<Held, Error> {
  let asked = format!("({WATCHES}, lurqHeld({}))", json!(whole));
  let mut held = Held::default();
  for (at, document) in documents(&view, &sessions).await?.into_iter().enumerate() {
    let mut said = match document.ask(&view, &asked, true).await {
      Some(said) if said["exceptionDetails"].is_null() => said,
      None if at > 0 => continue,
      _ => return Err(silent()),
    };
    let said = said["result"]["value"].take();
    for field in secrets.learn(&said) {
      held.is_seen |= field["seen"] == true;
      if whole.is_none()
        && document.0.is_empty()
        && let Some(node) = document.node(&view, &field["number"]).await
      {
        held.fields.push((String::new(), node));
      }
    }
    held
      .texts
      .push(serde_json::from_value(said["texts"].clone()).unwrap_or_default());
  }
  Ok(held)
}

impl Hosted {
  pub(crate) fn held(&self, whole: Option<bool>, answer: Promise<Held>) {
    let (view, sessions) = (self.view.clone(), self.sessions.clone());
    let secrets = self.plan.of.secrets.clone();
    turns::spawn(async move { answer.keep(held(view, sessions, secrets, whole).await) });
  }

  pub(crate) fn agent_writes(&self, text: Option<String>, answer: Promise<()>) {
    let (view, sessions) = (self.view.clone(), self.sessions.clone());
    turns::spawn(async move {
      let asked = format!("({WATCHES}, lurqAgentWrites({}))", json!(text));
      for document in documents(&view, &sessions).await.unwrap_or_default() {
        document.ask(&view, &asked, true).await;
      }
      answer.keep(Ok(()));
    });
  }
}

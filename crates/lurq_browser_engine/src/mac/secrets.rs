//! What the fields for passwords and codes hold, in each frame of a page (`js/secrets.js`).

use objc2::rc::Retained;
use objc2_web_kit::WKFrameInfo;
use serde_json::{Value, json};

use super::{hosted::Hosted, turns, view::View, world};
use crate::{
  Error, Pending,
  pending::{Promise, pending},
  secrets::Held,
};

fn ask(view: &Retained<View>, frame: &WKFrameInfo, asked: &str) -> Pending<Value> {
  let (promise, answer) = pending();
  world::ask(view, Some(frame), asked, move |said| promise.keep(said));
  answer
}

impl Hosted {
  fn documents(&self) -> Vec<(String, Retained<WKFrameInfo>)> {
    let frames = self.frames.borrow();
    frames
      .iter()
      .map(|(name, frame)| (name.clone(), frame.clone()))
      .collect()
  }

  pub(crate) fn held(&self, whole: Option<bool>, answer: Promise<Held>) {
    let (view, documents) = (self.view.clone(), self.documents());
    let secrets = self.plan.of.secrets.clone();
    turns::spawn(async move {
      let mut held = Held::default();
      for (name, frame) in documents {
        let said = match ask(&view, &frame, &format!("lurqHeld({})", json!(whole))).await {
          Ok(said) => said,
          // SAFETY: WebKit gave a whole frame.
          Err(_) if unsafe { frame.isMainFrame() } => {
            let why = "the page does not say what its fields hold";
            return answer.keep(Err(Error::Refused(why.into())));
          }
          // A frame may be gone since.
          Err(_) => continue,
        };
        for field in secrets.learn(&said) {
          held.is_seen |= field["seen"] == true;
          held
            .fields
            .extend(field["node"].as_u64().map(|node| (name.clone(), node)));
        }
        held
          .texts
          .push(serde_json::from_value(said["texts"].clone()).unwrap_or_default());
      }
      answer.keep(Ok(held));
    });
  }

  pub(crate) fn agent_writes(&self, text: Option<String>, answer: Promise<()>) {
    let (view, documents) = (self.view.clone(), self.documents());
    turns::spawn(async move {
      let asked = format!("void lurqAgentWrites({})", json!(text));
      for (_, frame) in documents {
        let _ = ask(&view, &frame, &asked).await;
      }
      answer.keep(Ok(()));
    });
  }
}

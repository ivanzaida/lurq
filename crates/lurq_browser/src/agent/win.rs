//! What an agent reads and does in a page of WebView2, by the DevTools protocol.

use std::collections::HashSet;

use serde_json::{Value, json};

use super::{
  Failure,
  outline::Frames,
  reads::{eval, in_time},
};
use crate::WebPage;

async fn ask(page: &WebPage, method: &str, params: Value) -> Result<Value, Failure> {
  in_time(page, page.cdp(method, params)).await
}

/// Calls a function on a node, and says what it returned. Once it was called it may have done something.
pub(super) async fn run_on(page: &WebPage, node: u64, function: &str, with: Value) -> Result<Value, Failure> {
  let found = ask(page, "DOM.resolveNode", json!({ "backendNodeId": node })).await?;
  let with: Vec<_> = with
    .as_array()
    .into_iter()
    .flatten()
    .map(|value| json!({ "value": value }))
    .collect();
  let call = json!({
    "objectId": found["object"]["objectId"],
    "functionDeclaration": function,
    "arguments": with,
    "returnByValue": true,
  });
  let called = ask(page, "Runtime.callFunctionOn", call).await;
  let mut said = called.map_err(Failure::begun)?;
  match said["exceptionDetails"]["exception"]["description"].as_str() {
    Some(thrown) => Err(Failure::from(thrown).begun()),
    None => Ok(said["result"]["value"].take()),
  }
}

/// The frames of the page's own process. One of another site speaks in a session apart.
fn frames_of(tree: &Value) -> Vec<Value> {
  let mut all = vec![tree["frame"]["id"].clone()];
  let within = tree["childFrames"].as_array().into_iter().flatten();
  all.extend(within.flat_map(frames_of));
  all
}

/// What the page says of itself, and each frame in it.
pub(super) async fn trees(page: &WebPage) -> Result<(Value, Frames), Failure> {
  let tree = ask(page, "Page.getFrameTree", json!({})).await?;
  let mut frames = Frames::new();
  for frame in frames_of(&tree["frameTree"]).into_iter().skip(1) {
    let frame = json!({ "frameId": frame });
    // One of another site has no tree here.
    if let Ok(owner) = ask(page, "DOM.getFrameOwner", frame.clone()).await
      && let Some(node) = owner["backendNodeId"].as_u64()
      && let Ok(tree) = ask(page, "Accessibility.getFullAXTree", frame).await
    {
      frames.insert(node, tree);
    }
  }
  let tree = ask(page, "Accessibility.getFullAXTree", json!({})).await?;
  Ok((tree, frames))
}

/// The fields' numbers in the tree, which are the browser's own.
pub(super) fn nodes(_page: &WebPage, fields: Vec<(String, u64)>) -> HashSet<u64> {
  fields.into_iter().map(|(_, node)| node).collect()
}

/// A JPEG of what is in view, or of the whole page, no taller than so.
pub(super) async fn picture(page: &WebPage, whole: Option<f64>) -> Result<Vec<u8>, Failure> {
  let said = ask(page, "Page.getLayoutMetrics", json!({})).await?;
  let of = &said[if whole.is_some() {
    "cssContentSize"
  } else {
    "cssVisualViewport"
  }];
  let side = |names: [&str; 2]| names.iter().find_map(|name| of[*name].as_f64()).unwrap_or_default();
  let (x, y) = (side(["pageX", "x"]), side(["pageY", "y"]));
  let (width, height) = (
    side(["clientWidth", "width"]),
    side(["clientHeight", "height"]).min(whole.unwrap_or(f64::MAX)),
  );
  let ratio = eval(page, "devicePixelRatio").await?.as_f64().unwrap_or(1.0);
  let clip = json!({ "x": x, "y": y, "width": width, "height": height, "scale": 1.0 / ratio });
  let shot = json!({ "format": "jpeg", "quality": 80, "clip": clip, "captureBeyondViewport": whole.is_some() });
  let said = ask(page, "Page.captureScreenshot", shot).await?;
  let data = said["data"].as_str().and_then(from_base64);
  data.ok_or_else(|| "the page gave no picture".into())
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
  let of = |byte: u8| match byte {
    b'A'..=b'Z' => Some(byte - b'A'),
    b'a'..=b'z' => Some(byte - b'a' + 26),
    b'0'..=b'9' => Some(byte - b'0' + 52),
    b'+' => Some(62),
    b'/' => Some(63),
    _ => None,
  };
  let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
  for four in text.trim_end_matches('=').as_bytes().chunks(4) {
    let mut bits = 0u32;
    for byte in four {
      bits = bits << 6 | u32::from(of(*byte)?);
    }
    bits <<= 6 * (4 - four.len());
    bytes.extend_from_slice(&bits.to_be_bytes()[1..four.len()]);
  }
  Some(bytes)
}

/// The middle of a node, brought into view.
pub(super) async fn middle(page: &WebPage, node: u64) -> Result<(f64, f64), Failure> {
  let of = json!({ "backendNodeId": node });
  ask(page, "DOM.scrollIntoViewIfNeeded", of.clone()).await?;
  let quads = ask(page, "DOM.getContentQuads", of).await?;
  let quad = quads["quads"][0].as_array().ok_or("the node has no box")?;
  let points: Vec<_> = quad.iter().filter_map(Value::as_f64).collect();
  let middle = |from: usize| points.iter().skip(from).step_by(2).sum::<f64>() / 4.0;
  Ok((middle(0), middle(1)))
}

pub(super) async fn press(page: &WebPage, (x, y): (f64, f64), twice: bool) -> Result<(), Failure> {
  let mouse = |kind: &str, count: u32| {
    let (button, buttons) = match kind {
      "mouseMoved" => ("none", 0),
      "mousePressed" => ("left", 1),
      _ => ("left", 0),
    };
    json!({ "type": kind, "x": x, "y": y, "button": button, "buttons": buttons, "clickCount": count })
  };
  ask(page, "Input.dispatchMouseEvent", mouse("mouseMoved", 0)).await?;
  for count in 1..=if twice { 2 } else { 1 } {
    for kind in ["mousePressed", "mouseReleased"] {
      let told = ask(page, "Input.dispatchMouseEvent", mouse(kind, count)).await;
      told.map_err(Failure::begun)?;
    }
  }
  Ok(())
}

/// By so many pixels, right and down.
pub(super) async fn wheel(page: &WebPage, (x, y): (f64, f64), (right, down): (f64, f64)) -> Result<(), Failure> {
  let wheel = json!({ "type": "mouseWheel", "x": x, "y": y, "deltaX": right, "deltaY": down });
  let told = ask(page, "Input.dispatchMouseEvent", wheel).await;
  told.map(drop).map_err(Failure::begun)
}

pub(super) async fn middle_of_view(page: &WebPage) -> Result<(f64, f64), Failure> {
  let said = ask(page, "Page.getLayoutMetrics", json!({})).await?;
  let side = |name: &str| said["cssVisualViewport"][name].as_f64().unwrap_or_default() / 2.0;
  Ok((side("clientWidth"), side("clientHeight")))
}

/// Gives a field the focus, with all it holds chosen.
pub(super) async fn select_all(page: &WebPage, node: u64) -> Result<(), Failure> {
  ask(page, "DOM.focus", json!({ "backendNodeId": node })).await?;
  let select = json!({ "type": "keyDown", "commands": ["selectAll"] });
  let told = ask(page, "Input.dispatchKeyEvent", select).await;
  told.map(drop).map_err(Failure::begun)
}

pub(super) async fn insert(page: &WebPage, text: &str) -> Result<(), Failure> {
  let told = ask(page, "Input.insertText", json!({ "text": text })).await;
  told.map(drop).map_err(Failure::begun)
}

/// The page answers after it took the keys it was given.
pub(super) async fn took(page: &WebPage) -> Result<(), Failure> {
  let told = ask(page, "Page.getNavigationHistory", json!({})).await;
  told.map(drop).map_err(Failure::begun)
}

/// An error says why it did not load.
pub(super) async fn load(page: &WebPage, address: &str) -> Result<(), Failure> {
  let said = ask(page, "Page.navigate", json!({ "url": address })).await;
  match said.map_err(Failure::begun)?["errorText"].as_str() {
    Some(error) => Err(Failure::from(error).begun()),
    None => Ok(()),
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_picture_comes_out_of_base64() {
    for (text, bytes) in [
      ("", ""),
      ("TQ==", "M"),
      ("TWE=", "Ma"),
      ("TWFu", "Man"),
      ("TWFuTQ==", "ManM"),
    ] {
      assert_eq!(from_base64(text).unwrap(), bytes.as_bytes());
    }
    assert_eq!(from_base64("/+8=").unwrap(), [255, 239]);
    assert_eq!(from_base64("T*=="), None);
  }
}

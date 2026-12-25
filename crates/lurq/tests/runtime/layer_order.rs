//! Open layers lie in the order they opened, as a browser's top layer holds them, whatever their order in the tree.

use lurq::{
  app::ctx::{Modal, ModalTarget},
  components::{Column, Popup, Row},
  core::{ElementRef, Signal},
  node::{Element, color::Color},
};

use crate::support::window::Window;

const RED: Color = Color::new(255, 0, 0, 255);
const BLUE: Color = Color::new(0, 0, 255, 255);

#[derive(Clone, Copy, Debug)]
enum Layer {
  Popup,
  Dialog,
}

/// Two layers, the first of the tree red and the second blue, each open while its signal is set.
fn two_layers(first: Layer, second: Layer) -> (Window, Signal<bool>, Signal<bool>) {
  let (is_first, is_second) = (Signal::new(false), Signal::new(false));
  let (first_open, second_open, anchor) = (is_first.clone(), is_second.clone(), ElementRef::new());
  let window = Window::of(400, 400, move |_| {
    let layer = |layer: Layer, open: &Signal<bool>, color: Color| -> Element {
      let content = Row::new().width(100.0).height(100.0).background(color);
      match layer {
        Layer::Popup => Popup::new(anchor.clone(), content).open(open.clone()).into(),
        Layer::Dialog => Modal::new(content).target(ModalTarget::Root).open(open.clone()).into(),
      }
    };
    let begins = Row::new().ref_element(anchor.clone()).width(50.0).height(20.0);
    Column::new()
      .child(begins)
      .child(layer(first, &first_open, RED))
      .child(layer(second, &second_open, BLUE))
      .into()
  });
  (window, is_first, is_second)
}

#[test]
fn the_layer_that_opened_last_is_over_the_others() {
  for (first, second) in [
    (Layer::Popup, Layer::Popup),
    (Layer::Popup, Layer::Dialog),
    (Layer::Dialog, Layer::Popup),
    (Layer::Dialog, Layer::Dialog),
  ] {
    let what = format!("{first:?} before {second:?} in the tree");
    let (mut window, is_first, is_second) = two_layers(first, second);
    is_second.set(true);
    window.turn();
    is_first.set(true);
    window.turn();
    assert!(
      window.painted(RED) > window.painted(BLUE),
      "{what}: the first opened last"
    );

    is_second.set(false);
    window.turn();
    is_second.set(true);
    window.turn();
    assert!(
      window.painted(BLUE) > window.painted(RED),
      "{what}: the second opened again"
    );
  }
}

#[test]
fn layers_that_open_together_keep_the_order_of_the_tree() {
  let (mut window, is_first, is_second) = two_layers(Layer::Popup, Layer::Popup);
  is_second.set(true);
  is_first.set(true);
  window.turn();
  assert!(window.painted(BLUE) > window.painted(RED));
}

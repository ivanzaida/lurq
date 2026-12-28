//! The line under a link in the color of the link's hovered state: under the link the pointer is on, and under no
//! other, whichever paragraph or cell of a table each is in (#518).

use lurq::{
  app::{
    App, Tree,
    component::Component,
    ctx::Ctx,
    theme::{MarkdownInlineStyle, MarkdownLinkState, MarkdownTextStyle},
  },
  components::{Markdown, MarkdownLinkPresentation, MarkdownProps},
  layout::{quad::QuadContent, text_style::TextUnderline},
  node::{Element, color::Color},
};

use crate::support::TestSurface;

const HOVERED: Color = Color::new(0, 0, 255, 255);

#[derive(Clone, PartialEq, lurq::DevtoolsInspectable)]
struct Props {
  source: String,
}

struct Page;

impl Component for Page {
  type Props = Props;

  fn create(_: &mut Ctx) -> Self {
    Self
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let source = ctx.props::<Props>().source.clone();
    let props = MarkdownProps::new(source).width(400.0).link_presentation(|_| {
      MarkdownLinkPresentation::link()
        .style(MarkdownInlineStyle {
          text: MarkdownTextStyle {
            underline: Some(TextUnderline {
              color: Some(Color::new(0, 0, 0, 0)),
              ..TextUnderline::new()
            }),
            ..MarkdownTextStyle::default()
          },
        })
        .hovered(MarkdownLinkState::new().underline_color(HOVERED))
    });
    ctx.mount::<Markdown>(props)
  }
}

/// Asserts that with the pointer on each of `links` the only line in the hovered color is the one under it.
fn assert_each_has_its_own_line(source: &str, links: &[&str]) {
  let (mut app, mut tree) = (App::new(), Tree::new());
  tree.resize(600, 300);
  tree.mount_root::<Page>(
    &mut app,
    Props {
      source: source.to_owned(),
    },
  );
  tree.pass(&mut app, &TestSurface);
  for words in links {
    let link = tree
      .find_element(|element| element.id().is_none() && element.text_content() == Some(*words))
      .unwrap_or_else(|| panic!("no link {words:?}"))
      .bounds();
    let (x, y) = link.center();
    tree.mouse_move(x, y);
    tree.request_redraw();
    tree.pass(&mut app, &TestSurface);
    let lines: Vec<_> = tree
      .painted_quads()
      .into_iter()
      .filter(|quad| matches!(quad.content, QuadContent::Rect { color, .. } if color == HOVERED))
      .map(|quad| (quad.x + quad.width / 2.0, quad.y))
      .collect();
    let [(line_x, line_y)] = lines[..] else {
      panic!("one line with the pointer on {words:?}, not {lines:?}");
    };
    assert!(
      (line_x - x).abs() < 2.0 && line_y >= link.y && line_y <= link.y + link.height + 2.0,
      "the line at {line_x}, {line_y} is under {words:?}, at {link:?}"
    );
  }
}

#[test]
fn the_line_is_under_the_hovered_link_of_each_paragraph() {
  assert_each_has_its_own_line(
    "First [one](https://a.example/1) and [two](https://a.example/2).\n\nNo link, but **bold**.\n\n\
     Third [three](https://a.example/3).\n\n- [four](https://a.example/4)",
    &["one", "two", "three", "four"],
  );
}

#[test]
fn the_line_is_under_the_hovered_link_of_each_cell() {
  assert_each_has_its_own_line(
    "Before [one](https://a.example/1).\n\n| a | b |\n|---|---|\n| [two](https://a.example/2) | \
     [three](https://a.example/3) |\n\nAfter [four](https://a.example/4).",
    &["one", "two", "three", "four"],
  );
}

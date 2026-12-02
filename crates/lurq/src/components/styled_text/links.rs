//! The links of a styled input as more than marks: each with the look its target has, and, where the input follows
//! its links, a node of the input placed on the link's words, as a `Markdown` paragraph's links are nodes of it
//! ([`crate::node::inline_link`]).

use std::{ops::Range, sync::Arc};

use super::StyledSpan;
use crate::{
  app::{
    events::MouseEvent,
    theme::{MarkdownInlineStyle, ThemeMarkdown},
  },
  components::markdown::{LinkTooltip, MarkdownLink, MarkdownLinkPresentation, TooltipHover},
};

/// What gives a link its look: [`RichTextEditor::link_presentation`](crate::ui::RichTextEditor::link_presentation).
pub(crate) type LinkPresenter = Arc<dyn Fn(&MarkdownLink) -> MarkdownLinkPresentation + Send + Sync>;
/// What is told of a link asked for beside what is open, with its press.
pub(crate) type LinkAside = Arc<dyn Fn(&MarkdownLink, &MouseEvent) + Send + Sync>;

/// How a styled input shows and follows its links: see [`TextInput::links`](crate::components::TextInput::links).
#[derive(Clone)]
pub(crate) struct InputLinks {
  /// The look of each link, by the link: none gives every link the look of the theme's text marks.
  pub(crate) presenter: Option<LinkPresenter>,
  /// The links of a document, each with the look the document found for it, in the order of the text: given, the
  /// presenter is not asked.
  pub(crate) shown: Option<Arc<[ShownLink]>>,
  /// Whether a plain press follows a link. Each link is then a node of the input: a stop of Tab that a press and
  /// Enter follow, under the pointer's cursor, with its hovered and focused looks and its tooltip.
  pub(crate) follow: bool,
  /// What a middle press, or a press or Enter with the platform's key or Shift, is told to in place of following
  /// the link.
  pub(crate) on_open_aside: Option<LinkAside>,
  /// What is told of every press on a link first, with the press: a document's `on_link_activate`.
  pub(crate) on_activate: Option<LinkAside>,
  /// What follows a link a plain press or Enter asks for, in place of the input's own handlers of a link's
  /// click: a document's, which knows the link by its place among the document's.
  pub(crate) on_follow: Option<Arc<dyn Fn(&MarkdownLink) + Send + Sync>>,
  /// The theme's Markdown, its colors resolved: the hovered and focused looks, the ring and the radius a
  /// presentation leaves unsaid.
  pub(crate) theme: Arc<ThemeMarkdown>,
  /// Where the links' tooltips are kept for what shows them, and the links they are written to as the input is
  /// built: none where nothing shows a tooltip.
  pub(crate) tooltips: Option<(TooltipHover, Arc<parking_lot::Mutex<Vec<LinkTooltip>>>)>,
}

/// The look of one link of a styled input, as its layout draws it.
#[derive(Clone, PartialEq)]
pub(crate) struct InputLinkLook {
  pub(crate) target: Arc<str>,
  /// The words drawn as the text around them, with nothing of a link.
  pub(crate) as_text: bool,
  /// The words' style over the paragraph's type, in place of the theme's mark of a link.
  pub(crate) style: Option<MarkdownInlineStyle>,
  /// What a document shows after the link's words (a host, an address): the bytes of each run, which are no part
  /// of what the document says ([`TextInputState::set_generated`](crate::node::node_kind::TextInputState)), and
  /// its style over the paragraph's type.
  pub(crate) runs: Vec<(Range<usize>, MarkdownInlineStyle)>,
  /// The child node of the input that is the link, where the input follows its links. The link's look under the
  /// pointer and with the focus is that node's, and is painted, never laid out.
  pub(crate) child: Option<usize>,
}

/// A link of a document as it is shown, which the document found the look of before its input was built: the
/// link, how it is presented, and where its parts are in the input's text.
#[derive(Clone)]
pub(crate) struct ShownLink {
  pub(crate) link: MarkdownLink,
  pub(crate) presentation: MarkdownLinkPresentation,
  /// The bytes of its words, with the joiners that keep them on a row where the link has runs.
  pub(crate) label: Range<usize>,
  /// The bytes from its first run to its last.
  pub(crate) trailing: Range<usize>,
  /// The bytes the pointer takes as the link's: its words, its runs and the marks between them.
  pub(crate) target: Range<usize>,
  /// The bytes of each run, with its style.
  pub(crate) runs: Vec<(Range<usize>, MarkdownInlineStyle)>,
}

/// A link of a styled input's text: its bytes, its target and its title.
pub(crate) type FoundLink = (Range<usize>, Arc<str>, Option<Arc<str>>);

/// The links of `spans`, in the order of the text: the bytes of each, its target and its title. Spans one after
/// another with one target are one link, whatever their other marks.
pub(crate) fn link_ranges(spans: &[StyledSpan]) -> Vec<FoundLink> {
  let mut links: Vec<FoundLink> = Vec::new();
  for span in spans {
    let Some(target) = &span.style.link else {
      continue;
    };
    match links.last_mut() {
      Some((range, held, _)) if range.end == span.range.start && held == target => range.end = span.range.end,
      _ => links.push((span.range.clone(), target.clone(), span.style.link_title.clone())),
    }
  }
  links
}

/// The look each of `links` (the links of the text as it is now) has among `looks` (those the input was built
/// with): the one at its place where the target is the same, or else the first of its target. An edit the input
/// was not built again after may have moved the links.
pub(crate) fn looks_of<'a>(links: &[FoundLink], looks: &'a [InputLinkLook]) -> Vec<Option<&'a InputLinkLook>> {
  links
    .iter()
    .enumerate()
    .map(|(index, (_, target, _))| {
      looks
        .get(index)
        .filter(|look| look.target == *target)
        .or_else(|| looks.iter().find(|look| look.target == *target))
    })
    .collect()
}

use std::{
  cell::RefCell,
  collections::{HashMap, HashSet},
  sync::{Arc, Mutex},
};

use crate::{
  app::{
    component::Component,
    ctx::Ctx,
    theme::{MarkdownBlockStyle, Theme, ThemeMarkdown},
  },
  components::Column,
  core::{Memo, Signal},
  layout::text_style::TextStyle,
  markdown::{MarkdownBlock, MarkdownDocument, MarkdownHeadingLevel, MarkdownInline},
  node::{Element, Node, dimension::Dimension, node_kind::NodeKind, text_highlight::TextHighlight},
  ui::{Case, CodeBlock, InlineCode, InlineCodePart, Kbd, KbdPart, Length},
};

mod document;
mod links;
mod list_view;
mod mounted_code;
mod presented;
mod sizing;
mod tooltip;

use links::{MarkdownJump, MarkdownLinkActivator, MarkdownLinkCallback, MarkdownLinkPresenter};
pub use links::{MarkdownLink, MarkdownLinkPresentation, MarkdownRun};
pub use list_view::MarkdownList;

/// What gives a document's fenced code blocks what a [`CodeBlock`] has: see [`MarkdownProps::code_blocks`].
pub type MarkdownCodeBlocks = Arc<dyn Fn(CodeBlock, &MarkdownCode<'_>) -> CodeBlock + Send + Sync>;

/// A code block of a document, as [`MarkdownProps::code_blocks`] is told it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarkdownCode<'a> {
  /// Its code, without the newline at its end.
  pub code: &'a str,
  /// The language its fence names (```` ```rust ````), where it names one.
  pub language: Option<&'a str>,
}

impl MarkdownCode<'_> {
  /// How many lines its code has: what a bar that says *22 lines* says.
  pub fn lines(&self) -> usize {
    self.code.split('\n').count()
  }
}
use list_view::MarkdownListView;

/// What a task's change tells the app: the task's index among the document's tasks, and whether it is checked now.
pub(super) type TaskCallback = Arc<dyn Fn(usize, bool) + Send + Sync>;
use sizing::FILL_WIDTH;
pub(crate) use tooltip::{LinkTooltip, LinkTooltips, LinkTooltipsProps, TooltipHover, TooltipKey};

#[derive(Clone)]
pub struct MarkdownProps {
  source: Arc<str>,
  style: TextStyle,
  theme: Option<ThemeMarkdown>,
  selectable: bool,
  width: Option<Dimension>,
  fit_content: bool,
  on_link_select: Option<MarkdownLinkCallback>,
  on_link_activate: Option<MarkdownLinkActivator>,
  on_link_open_aside: Option<MarkdownLinkActivator>,
  link_presentation: Option<MarkdownLinkPresenter>,
  list_view: Option<MarkdownListView>,
  highlights: Arc<[TextHighlight]>,
  on_task_change: Option<TaskCallback>,
  code_block: Option<MarkdownCodeBlocks>,
  wiki_title: Option<WikiTitle>,
}

/// What gives a wiki link's target its title, where the document reads wiki links.
type WikiTitle = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

impl PartialEq for MarkdownProps {
  fn eq(&self, other: &Self) -> bool {
    self.source == other.source
      && self.style == other.style
      && self.theme == other.theme
      && self.selectable == other.selectable
      && self.width == other.width
      && self.fit_content == other.fit_content
      && same_callback(&self.on_link_select, &other.on_link_select)
      && same_callback(&self.on_link_activate, &other.on_link_activate)
      && same_callback(&self.on_link_open_aside, &other.on_link_open_aside)
      && same_callback(&self.link_presentation, &other.link_presentation)
      && same_callback(&self.list_view, &other.list_view)
      && same_callback(&self.on_task_change, &other.on_task_change)
      && same_callback(&self.code_block, &other.code_block)
      && same_callback(&self.wiki_title, &other.wiki_title)
      && self.highlights == other.highlights
  }
}

impl MarkdownProps {
  pub fn new(source: impl Into<Arc<str>>) -> Self {
    Self {
      source: source.into(),
      style: TextStyle::default(),
      theme: None,
      selectable: false,
      width: None,
      fit_content: false,
      on_link_select: None,
      on_link_activate: None,
      on_link_open_aside: None,
      link_presentation: None,
      list_view: None,
      highlights: Arc::from([]),
      on_task_change: None,
      code_block: None,
      wiki_title: None,
    }
  }

  /// Reads `[[target]]` and `[[target|words]]` as wiki links: links to `target`, which show their words, or where
  /// they have none the title `title` gives the target, else the target itself. A press follows one as it does any
  /// link: [`on_link_select`](Self::on_link_select) and [`on_link_activate`](Self::on_link_activate) are told it,
  /// its [`destination`](MarkdownLink::destination) the target, and without them a target that is a path of the app
  /// (`/slug`) navigates the router. Without this `[[target]]` is text.
  ///
  /// ```
  /// use lurq::components::MarkdownProps;
  ///
  /// let page = MarkdownProps::new("See [[/roadmap]] and [[/team|the team]].")
  ///   .wiki_links(|target| (target == "/roadmap").then(|| "Roadmap 2027".to_string()));
  /// ```
  pub fn wiki_links(mut self, title: impl Fn(&str) -> Option<String> + Send + Sync + 'static) -> Self {
    self.wiki_title = Some(Arc::new(title));
    self
  }

  /// The document as these props read it: with wiki links where they are asked for, each a link titled.
  fn read(&self, source: &str) -> MarkdownDocument {
    let options = crate::markdown::MarkdownOptions::new().wiki_links(self.wiki_title.is_some());
    let mut document = crate::markdown::parse_markdown_with(source, options);
    self.titled(&mut document);
    document
  }

  /// Turns the wiki links of `document` into links, titled by the app's resolver.
  fn titled(&self, document: &mut MarkdownDocument) {
    if let Some(title) = &self.wiki_title
      && document.has_wiki_links()
    {
      document.resolve_wiki_links(&|target| title(target));
    }
  }

  /// Gives each of the document's code blocks what a [`CodeBlock`] has, as the block lurq builds is given to
  /// `blocks` with its code and its language, and what it returns is drawn: a fold after 8 lines and a bar that
  /// says how many lines it has, a state of the theme's recipe, a scroll part of its own.
  ///
  /// ```
  /// use lurq::components::MarkdownProps;
  ///
  /// let brief = MarkdownProps::new("```rust\nfn main() {}\n```").code_blocks(|block, code| {
  ///   block.bar_meta(&format!("{} lines", code.lines())).fold(8)
  /// });
  /// ```
  ///
  /// A block that folds is mounted on its own, as a long one is, so that a person unfolds it: it is selectable by
  /// itself where the document's words are, and the document's highlights do not run through it. Made once and
  /// kept, `blocks` builds nothing again on a render that changes nothing; a new one each render builds every
  /// block again.
  pub fn code_blocks(
    mut self,
    blocks: impl Fn(CodeBlock, &MarkdownCode<'_>) -> CodeBlock + Send + Sync + 'static,
  ) -> Self {
    self.code_block = Some(Arc::new(blocks));
    self
  }

  /// Called when a person checks or unchecks a task (`- [ ]`, `- [x]`),
  /// with the task's index among the document's tasks, from 0, and whether
  /// it is checked now. The source is the app's: it writes the change into
  /// it. Without it a task's box is read only: it says whether the task is
  /// done, takes neither the pointer nor the focus, and is in the
  /// checkbox's disabled look. It is also in the checkbox's state
  /// `read_only`, which a theme's rules for `Checkbox` can draw apart from
  /// a disabled checkbox's, as
  /// `recipe.when(Selector::new().state("read_only"), CheckboxPart::Root, |s| s.opacity(1.0))`.
  pub fn on_task_change(mut self, handler: impl Fn(usize, bool) + Send + Sync + 'static) -> Self {
    self.on_task_change = Some(Arc::new(handler));
    self
  }

  pub fn styled(source: impl Into<Arc<str>>, style: TextStyle) -> Self {
    Self::new(source).style(style)
  }

  pub fn style(mut self, style: TextStyle) -> Self {
    self.style = style;
    self
  }

  pub fn theme(mut self, theme: ThemeMarkdown) -> Self {
    self.theme = Some(theme);
    self
  }

  /// Fills behind ranges of the document's words, such as the matches of a
  /// search: one per laid-out line a range covers, each in its own color,
  /// under the glyphs and under a selection. Ranges are in bytes of the
  /// document's rendered text ([`Self::rendered_text`]), not of its source;
  /// a range may run over several paragraphs. Links, code and lists render
  /// as without them.
  pub fn highlights(mut self, highlights: impl Into<Arc<[TextHighlight]>>) -> Self {
    self.highlights = highlights.into();
    self
  }

  /// The document's words as it renders them, the text
  /// [`Self::highlights`] ranges index: each paragraph, heading, table cell,
  /// code block and HTML block in document order, one line feed between
  /// two. List markers, footnote labels and a code block's language are not
  /// in it, nor link marks added for display; a link is its words. Search
  /// this text to find what to highlight. Built with these props' link
  /// presentation and list view; it renders the document to find it.
  pub fn rendered_text(&self) -> String {
    let (_, text) = self.still(&crate::ui::current_theme());
    text
  }

  /// The document in `theme` once, with nothing kept: its links followed
  /// as the props say, with no tooltips, every `<details>` as it begins,
  /// and no way to a footnote but the scroll. For a window of its own, a
  /// test, a picture. Mounted ([`Markdown::mount`]) it keeps what a person
  /// does to it.
  pub fn build(&self, theme: &Theme) -> Element {
    let (element, _) = self.still(theme);
    element
  }

  /// The document built in `theme` with nothing kept, and its rendered text.
  fn still(&self, ui: &Theme) -> (Element, String) {
    let document = self.read(&self.source);
    let theme = self
      .theme
      .clone()
      .unwrap_or_else(|| ui.markdown().clone())
      .resolve(&ui.palette());
    let follow = document::Follow {
      activate: self.on_link_activate.clone(),
      aside: self.on_link_open_aside.clone(),
      select: Some(self.follows(
        #[cfg(feature = "router")]
        None,
        None,
      )),
      tooltips: None,
      turn: None,
      jumps: false,
    };
    let drawn = document::draw(
      self,
      &document,
      ui,
      &theme,
      &document::Held::new(),
      follow,
      None,
      None,
      &[],
    );
    let _ = drawn.landed;
    (self.framed(drawn.element), drawn.text)
  }

  /// The document's root: a column the input stands in, as wide as the props say.
  fn framed(&self, input: Element) -> Element {
    let mut root = Column::new().overflow_visible().child(input);
    if self.fit_content {
      root = root.width(Dimension::Auto).max_width(FILL_WIDTH);
    }
    let mut element: Element = root.into();
    if let Some(width) = self.width {
      element = element.map_node(|node| node.width(width));
    }
    element
  }

  /// What a plain press on a link and Enter do: a reference to a footnote goes to the footnote, in the
  /// document; any other link is told to `on_link_select`, and without it and without `on_link_activate` a link
  /// to a path of the app navigates the router, where there is one.
  fn follows(
    &self,
    #[cfg(feature = "router")] navigator: Option<crate::router::Navigator>,
    jump: Option<MarkdownJump>,
  ) -> Arc<dyn Fn(&MarkdownLink) + Send + Sync> {
    let select = self.on_link_select.clone();
    #[cfg(feature = "router")]
    let activates = self.on_link_activate.is_some();
    Arc::new(move |link: &MarkdownLink| {
      if link
        .destination()
        .starts_with(crate::components::styled_text::FOOTNOTE_LINK)
        || link.destination().starts_with(document::REFERENCE_LINK)
      {
        if let Some(jump) = &jump {
          jump(link.destination());
        }
        return;
      }
      if let Some(select) = &select {
        select(link);
        return;
      }
      #[cfg(feature = "router")]
      if !activates
        && let Some(navigator) = &navigator
        && links::is_router_link(link.destination())
      {
        navigator.push(link.destination().to_owned());
      }
    })
  }

  pub fn selectable(mut self, selectable: bool) -> Self {
    self.selectable = selectable;
    self
  }

  pub fn width(mut self, width: impl Into<Dimension>) -> Self {
    self.width = Some(width.into());
    self
  }

  /// Sizes the document to its content instead of filling its container,
  /// like CSS `width: fit-content; max-width: 100%`: the document is as wide
  /// as its widest block, and never wider than its container, where its
  /// text wraps. Off by default: the document and every block in it fill the
  /// container's width.
  ///
  /// A short message is as wide as its longest line, so a chat bubble around
  /// it hugs its text. Every block is then stretched to the document's
  /// width, as CSS blocks are: a code block's box and a rule span the widest
  /// block. A code block does not wrap, so it is as wide as its longest line
  /// up to the container's width, and a longer line scrolls sideways inside
  /// its box, as when filling. A table still fills the container's width, since its
  /// columns share that width and line up across its rows. An explicit
  /// [`width`](Self::width) sets the document's width as before.
  ///
  /// The container's width is the most a `Column` gives its children. A `Row`
  /// gives its children unbounded width, so a bubble in a row needs a
  /// `max_width` of `Dimension::Pct(100.0)` (or a `flex_shrink` factor) for
  /// its text to wrap at the row's width.
  pub fn fit_content(mut self, fit_content: bool) -> Self {
    self.fit_content = fit_content;
    self
  }

  /// Called when a link is followed: clicked with the left button, or Enter
  /// while it has keyboard focus. It runs inside the input's dispatch, so
  /// [`is_synthetic_input`](crate::app::events::is_synthetic_input) tells a
  /// person's press from synthetic input (an MCP client's). It is given the
  /// same [`MarkdownLink`] the presentation hook saw, with its
  /// [`index`](MarkdownLink::index). Without it and without
  /// [`on_link_activate`](Self::on_link_activate), a link to an in-app path
  /// (`/`, `#` or `?`) navigates the router, when there is one.
  pub fn on_link_select(mut self, f: impl Fn(&MarkdownLink) + Send + Sync + 'static) -> Self {
    self.on_link_select = Some(Arc::new(f));
    self
  }

  /// Called when a link is activated, with the input that did it: a left
  /// click, a middle click, or Enter while the link has keyboard focus. The
  /// [`MouseEvent`](crate::app::events::MouseEvent) says which: its `button`
  /// (`Left` or `Middle`; `Left` for Enter), its modifiers (`shift`, `ctrl`,
  /// `alt`, and `meta`: Cmd on macOS, the Windows key on Windows) and
  /// `from_keyboard` for Enter. An app follows browser rules with it: a
  /// middle click or Ctrl+click (Cmd+click on macOS) opens the link in the
  /// background, Ctrl+Shift+click opens it in front.
  ///
  /// A middle click is a press and a release of the middle button on the
  /// same link, like a left click. Its press starts no text selection or
  /// drag. A press released off the link activates nothing, and neither
  /// does a press on one link released on another more than a few pixels
  /// away; closer, the link under the release activates, as with a left
  /// click.
  /// The callback runs inside the input's dispatch, so
  /// [`is_synthetic_input`](crate::app::events::is_synthetic_input) tells a
  /// person from an MCP client here too.
  ///
  /// It runs before [`on_link_select`](Self::on_link_select), which still
  /// gets left clicks and Enter when both are set. With it, a link to an
  /// in-app path no longer navigates the router by itself.
  pub fn on_link_activate(
    mut self,
    f: impl Fn(&MarkdownLink, &crate::app::events::MouseEvent) + Send + Sync + 'static,
  ) -> Self {
    self.on_link_activate = Some(Arc::new(f));
    self
  }

  /// Called when a person asks for a link beside what is open, in place of following it, as
  /// [`ListItem::on_open_aside`](crate::ui::ListItem::on_open_aside) is: a middle click, or a click with Ctrl held
  /// (Cmd on macOS) and Ctrl+Enter while the link has the focus. An app with tabs opens the link in a new one. It
  /// is given the link and the press, whose `shift` asks for a tab that is switched to. Such a press is its alone:
  /// [`on_link_select`](Self::on_link_select) is not called and the router is not navigated.
  /// [`on_link_activate`](Self::on_link_activate), where it is set too, is told of the press first, as of every
  /// one.
  ///
  /// ```
  /// use lurq::components::MarkdownProps;
  ///
  /// let page = MarkdownProps::new("See [the roadmap](/roadmap).")
  ///   .on_link_select(|link| println!("open {}", link.destination()))
  ///   .on_link_open_aside(|link, press| println!("open {} in a new tab, switched to: {}", link.destination(), press.shift));
  /// ```
  pub fn on_link_open_aside(
    mut self,
    f: impl Fn(&MarkdownLink, &crate::app::events::MouseEvent) + Send + Sync + 'static,
  ) -> Self {
    self.on_link_open_aside = Some(Arc::new(f));
    self
  }

  /// Decides how each link is shown: as a link with its own looks, trailing
  /// runs and tooltip, or as text ([`MarkdownLinkPresentation`]). It is
  /// called once per link and render with the exact link the document
  /// follows, so what a link shows always comes from the destination it
  /// opens. Without it, every link is a link in the theme's looks.
  ///
  /// A link stays inside its paragraph's text, which wraps and selects as
  /// one. A link is a Tab stop (in document order), Enter and a click follow
  /// it, and the pointer over it shows a pointer cursor. Its hovered and
  /// focused looks recolor its words, underline and trailing runs and can
  /// fill behind its words; keyboard focus also draws a ring around them. A
  /// link presented with [`MarkdownLinkPresentation::pointer_only`] is no
  /// Tab stop and takes no focus.
  ///
  /// Keep the props (or the closure's `Arc`) across renders where you can:
  /// props with a new closure compare unequal and render the document again.
  pub fn link_presentation(
    mut self,
    f: impl Fn(&MarkdownLink) -> MarkdownLinkPresentation + Send + Sync + 'static,
  ) -> Self {
    self.link_presentation = Some(Arc::new(f));
    self
  }

  /// Lets the app draw a list block itself: called for every list of the
  /// document, it returns the element to draw instead, or `None` to draw the
  /// list as usual. Decide from [`MarkdownList::items`] before drawing
  /// anything with the list's `inlines` or `blocks`, since drawing numbers
  /// the links it draws.
  pub fn list_view(mut self, f: impl Fn(&MarkdownList<'_>) -> Option<Element> + Send + Sync + 'static) -> Self {
    self.list_view = Some(Arc::new(f));
    self
  }
}

fn same_callback<T: ?Sized>(left: &Option<Arc<T>>, right: &Option<Arc<T>>) -> bool {
  match (left, right) {
    (None, None) => true,
    (Some(left), Some(right)) => Arc::ptr_eq(left, right),
    _ => false,
  }
}

#[cfg(feature = "devtools")]
impl crate::app::component::DevtoolsInspectable for MarkdownProps {
  fn write_info(&self, buffer: &mut Vec<crate::app::component::ComponentInfo>) {
    buffer.push(crate::app::component::ComponentInfo::with_value(
      "source",
      std::any::type_name::<Arc<str>>(),
      format!("len={}", self.source.len()),
    ));
  }
}

/// The document once, in the theme of what is being rendered, with nothing kept ([`MarkdownProps::build`]).
impl From<MarkdownProps> for Element {
  fn from(props: MarkdownProps) -> Self {
    props.build(&crate::ui::current_theme())
  }
}

pub struct Markdown {
  source: Signal<Arc<str>>,
  /// Whether the document reads wiki links.
  wiki: Signal<bool>,
  document: Memo<MarkdownDocument>,
  hover: TooltipHover,
  /// The `<details>` a person turned from how they began, by ordinal.
  details: Signal<Vec<usize>>,
  /// A jump asked for (a footnote, the way back from one): the anchor, and the render that takes it.
  pending_jump: Arc<Mutex<Option<String>>>,
  jumps: Signal<u64>,
  /// What the document's input reads, kept over its renders.
  held: document::Held,
  /// Where a jump lands: an element placed at a byte of the document's text.
  landing: crate::core::ElementRef,
  /// The tooltips of the document's links, as its input found them.
  tooltips: Arc<parking_lot::Mutex<Vec<LinkTooltip>>>,
}

impl Markdown {
  pub fn mount(ctx: &mut Ctx, props: MarkdownProps) -> Element {
    ctx.mount::<Self>(props)
  }
}

impl Component for Markdown {
  type Props = MarkdownProps;

  fn create(ctx: &mut Ctx) -> Self {
    let source = ctx.signal(ctx.props::<Self::Props>().source.clone());
    let wiki = ctx.signal(ctx.props::<Self::Props>().wiki_title.is_some());
    let (memo_source, memo_wiki) = (source.clone(), wiki.clone());
    let document = ctx.memo(move || {
      let options = crate::markdown::MarkdownOptions::new().wiki_links(memo_wiki.get());
      crate::markdown::parse_markdown_with(&memo_source.get(), options)
    });
    let hover = TooltipHover::new(|fire| ctx.create_timeout(std::time::Duration::ZERO, fire));
    Self {
      source,
      wiki,
      document,
      hover,
      details: ctx.signal(Vec::new()),
      pending_jump: Arc::new(Mutex::new(None)),
      jumps: ctx.signal(0),
      // Signals of its own, and no state of the component: a render writes them, and is not asked for again.
      held: document::Held::new(),
      landing: crate::core::ElementRef::new(),
      tooltips: Arc::default(),
    }
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let props = ctx.props::<Self::Props>().clone();
    if self.source.get_untracked() != props.source {
      self.source.set(props.source.clone());
    }
    if self.wiki.get_untracked() != props.wiki_title.is_some() {
      self.wiki.set(props.wiki_title.is_some());
    }
    let ui = ctx.theme().clone();
    // The document's colors are the palette's roles: drawn in the theme it is in.
    let theme = props
      .theme
      .clone()
      .unwrap_or_else(|| ui.markdown().clone())
      .resolve(&ui.palette());
    self.hover.set_delay(theme.link_tooltip_delay);
    let mut document = self.document.get();
    // The titles are the app's as it renders: a page renamed is shown by its new title.
    props.titled(&mut document);
    // A jump to a footnote or back: the render it asks for scrolls to the anchor.
    let _ = self.jumps.get();
    let jump: MarkdownJump = {
      let (pending, jumps) = (self.pending_jump.clone(), self.jumps.clone());
      Arc::new(move |target: &str| {
        *pending.lock().unwrap() = Some(target.to_owned());
        jumps.update(|count| *count += 1);
      })
    };
    self.tooltips.lock().clear();
    // A jump to a footnote lands where its text starts.
    let target = self.pending_jump.lock().unwrap().take();
    let follow = document::Follow {
      activate: props.on_link_activate.clone(),
      aside: props.on_link_open_aside.clone(),
      select: Some(props.follows(
        #[cfg(feature = "router")]
        ctx.use_context::<crate::router::Navigator>(),
        Some(jump),
      )),
      tooltips: Some((self.hover.clone(), self.tooltips.clone())),
      jumps: true,
      // A person's press turns a `<details>` block from how it began: the document keeps which, and is rendered
      // again as it was turned.
      turn: Some({
        let details = self.details.clone();
        Arc::new(move |ordinal: usize| {
          details.update(|turned| match turned.iter().position(|at| *at == ordinal) {
            Some(index) => {
              turned.remove(index);
            }
            None => turned.push(ordinal),
          })
        })
      }),
    };
    let turned = self.details.get();
    let drawn = {
      let mount = RefCell::new(&mut *ctx);
      let landing = target.as_deref().map(|target| (self.landing.clone(), target));
      document::draw(
        &props,
        &document,
        &ui,
        &theme,
        &self.held,
        follow,
        landing,
        Some(&mount),
        &turned,
      )
    };
    if let Some(byte) = drawn.landed {
      ctx.scroll_range_into_view(&self.landing, byte..byte + 1);
    }
    let base_style = document_style(&props.style, &ui);
    let mut root = Column::new().overflow_visible().child(drawn.element);
    if props.fit_content {
      root = root.width(Dimension::Auto).max_width(FILL_WIDTH);
    }
    let tooltips = std::mem::take(&mut *self.tooltips.lock());
    // The anchors of links that are gone are forgotten.
    self.hover.keep_anchors(&tooltips);
    if !tooltips.is_empty() {
      root = root.child(ctx.mount::<LinkTooltips>(LinkTooltipsProps {
        tooltips: tooltips.into(),
        shown: self.hover.shown(),
        style: base_style,
        text: theme.link_tooltip.clone(),
        panel: theme.link_tooltip_box.clone(),
      }));
    }
    let mut element: Element = root.into();
    if let Some(width) = props.width {
      element = element.map_node(|node| node.width(width));
    }
    element
  }
}

/// The number of each footnote the text refers to, by label: in the order
/// of the first reference to each, as GitHub numbers them. A footnote with
/// no definition has none.
fn footnote_numbers(document: &MarkdownDocument) -> HashMap<String, usize> {
  fn definitions<'d>(blocks: &'d [MarkdownBlock], found: &mut HashSet<&'d str>) {
    for block in blocks {
      if let MarkdownBlock::FootnoteDefinition { label, .. } = block {
        found.insert(label);
      }
    }
  }
  fn references(inlines: &[MarkdownInline], order: &mut Vec<String>) {
    for inline in inlines {
      match inline {
        MarkdownInline::FootnoteReference(label) if !order.contains(label) => order.push(label.clone()),
        MarkdownInline::Emphasis(children)
        | MarkdownInline::Strong(children)
        | MarkdownInline::Strikethrough(children)
        | MarkdownInline::Link { children, .. } => references(children, order),
        _ => {}
      }
    }
  }
  fn walk(blocks: &[MarkdownBlock], order: &mut Vec<String>) {
    for block in blocks {
      match block {
        MarkdownBlock::Paragraph(inlines) | MarkdownBlock::Heading { children: inlines, .. } => {
          references(inlines, order)
        }
        MarkdownBlock::BlockQuote(blocks)
        | MarkdownBlock::Admonition { blocks, .. }
        | MarkdownBlock::Details { blocks, .. }
        | MarkdownBlock::FootnoteDefinition { blocks, .. } => walk(blocks, order),
        MarkdownBlock::List { items, .. } => {
          for item in items {
            walk(&item.blocks, order);
          }
        }
        MarkdownBlock::Table { rows, .. } => {
          for row in rows {
            for cell in &row.cells {
              references(cell, order);
            }
          }
        }
        _ => {}
      }
    }
  }
  let mut defined = HashSet::new();
  definitions(&document.blocks, &mut defined);
  let mut order = Vec::new();
  walk(&document.blocks, &mut order);
  order
    .into_iter()
    .filter(|label| defined.contains(label.as_str()))
    .enumerate()
    .map(|(index, label)| (label, index + 1))
    .collect()
}

/// The fills behind code and keys in a sentence: `ui::InlineCode`'s box and
/// `ui::Kbd`'s, as the theme draws them. A fill's vertical padding is the
/// part's; the paragraph sets it to the height of the part's box.
fn mark_fills(ui: &Theme) -> (Option<TextHighlight>, Option<TextHighlight>) {
  let code = ui.resolve::<InlineCode>(&Case::new(), None).part(InlineCodePart::Root);
  let key = ui.resolve::<Kbd>(&Case::new(), None).part(KbdPart::Key);
  let code_fill = crate::ui::fill_of(&code, 0..0);
  // A key's box is as high as the part says: its padding is that height.
  let key_height = match key.rest().height.and_then(|height| height.resolve(ui)) {
    Some(Dimension::Px(px)) => px,
    _ => 20.0,
  };
  let kbd_fill = crate::ui::fill_of(&key, 0..0).map(|fill| {
    let across = fill.padding.0;
    fill.padding(across, key_height)
  });
  let _ = Length::Fill;
  (code_fill, kbd_fill)
}

/// The fill behind a tag in a sentence: a secondary `ui::Badge`'s box, as high as its part says.
fn tag_fill(ui: &Theme) -> Option<TextHighlight> {
  let badge = ui
    .resolve::<crate::ui::Badge>(&Case::new().variant(crate::ui::BadgeVariant::Secondary), None)
    .part(crate::ui::BadgePart::Root);
  let height = match badge.rest().height.and_then(|height| height.resolve(ui)) {
    Some(Dimension::Px(px)) => px,
    _ => 22.0,
  };
  crate::ui::fill_of(&badge, 0..0).map(|fill| {
    let across = fill.padding.0;
    fill.padding(across, height)
  })
}

/// The text of `code` in a code block's nodes.
fn code_text<'n>(node: &'n mut Node, code: &str) -> Option<&'n mut Node> {
  if matches!(node.node_kind, NodeKind::RichText { .. }) && node.text_content() == Some(code) {
    return Some(node);
  }
  node.children.iter_mut().find_map(|child| code_text(child, code))
}

fn table_line_color(theme: &ThemeMarkdown) -> Option<crate::node::TextColor> {
  theme
    .table_box
    .border_color
    .clone()
    .or_else(|| theme.table_box.background.clone())
}

/// Gives `column` the box `style`. A Markdown box is always a container
/// around its content, never the content itself: a `Text` or `RichText` leaf
/// with padding grows by it, but lurq paints the leaf's words over its whole
/// rect, padding included, so the words would start at the box's edge.
fn apply_column_box(mut column: Column, style: &MarkdownBlockStyle, include_border: bool) -> Column {
  if let Some(padding) = style.padding {
    column = column.padding(padding);
  }
  if let Some(background) = style.background.clone() {
    column = column.background(background);
  }
  if include_border && let (Some(width), Some(color)) = (style.border_width, style.border_color.clone()) {
    column = column.border_inside(width, color);
  }
  if let Some(radius) = style.radius {
    column = column.rounded(radius);
  }
  column
}

/// A heading's style: the theme's type of its level (`TypographyStyle::Heading1`
/// to `Heading6`, the sixth in capitals) in the document's color, with what
/// the Markdown theme says of headings and of its level over it.
fn heading_style(theme: &ThemeMarkdown, level: MarkdownHeadingLevel, base_style: &TextStyle, ui: &Theme) -> TextStyle {
  use crate::app::theme::TypographyStyle;
  let role = match level {
    MarkdownHeadingLevel::H1 => TypographyStyle::Heading1,
    MarkdownHeadingLevel::H2 => TypographyStyle::Heading2,
    MarkdownHeadingLevel::H3 => TypographyStyle::Heading3,
    MarkdownHeadingLevel::H4 => TypographyStyle::Heading4,
    MarkdownHeadingLevel::H5 => TypographyStyle::Heading5,
    MarkdownHeadingLevel::H6 => TypographyStyle::Heading6,
  };
  let mut scale = ui.typography_style(role);
  scale.color = base_style.color;
  let shared = theme.heading.apply(&scale);
  match level {
    MarkdownHeadingLevel::H1 => theme.heading_1.apply(&shared),
    MarkdownHeadingLevel::H2 => theme.heading_2.apply(&shared),
    MarkdownHeadingLevel::H3 => theme.heading_3.apply(&shared),
    MarkdownHeadingLevel::H4 => theme.heading_4.apply(&shared),
    MarkdownHeadingLevel::H5 => theme.heading_5.apply(&shared),
    MarkdownHeadingLevel::H6 => theme.heading_6.apply(&shared),
  }
}

/// The document's text: the style the app gives, or the theme's `Article`
/// (15 on lines of 1.65) where it gives none, in the theme's foreground where
/// it names no color.
fn document_style(style: &TextStyle, ui: &Theme) -> TextStyle {
  let mut style = if *style == TextStyle::default() {
    ui.typography_style(crate::app::theme::TypographyStyle::Article)
  } else {
    style.clone()
  };
  style.color = ui.palette().text_color(&style);
  style
}

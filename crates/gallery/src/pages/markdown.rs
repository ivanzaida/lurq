//! The page of Markdown: its playground with the source beside the document,
//! the board's document of two pages, and each block on its own.

use std::sync::Arc;

use lurq::{
  app::{component::Component, ctx::Ctx, theme::PaletteColor},
  components::{Column, Markdown, MarkdownProps, Row},
  core::Signal,
  layout::{Alignment, text_style::TextStyle},
  node::{Element, text_highlight::TextHighlight},
  ui::Textarea,
};

use crate::{
  doc::{Frame, Header, Section},
  kit::{FILL, props_table},
  playground::{Playground, Shown, Spec, divider, flag},
};

/// The board's document, its first page.
/// The repository's README: a whole document, as the demo the gallery replaced showed it.
const README: &str = include_str!("../../../../README.md");

const PAGE_ONE: &str = "# Blur and frosted glass

A node can blur itself, or blur whatever is painted behind it. Both follow transforms and rounded clips.

Text can be **bold**, *italic*, ~~struck~~ or a [link](https://lurq.dev \"lurq.dev\").

## Getting started

1. Add the blur feature flag
2. Set a radius on the node
3. Run the demo

### What it supports

- Backdrop blur
  - Follows rounded clips
  - Follows transforms
- Subtree blur

- [x] Blur a node and its subtree
- [x] Blur what is painted behind
- [ ] Animate the radius

> A design system is a set of decisions you no longer have to make.

### Code

Call `ctx.theme()` during render.

```rust
fn main() {
  let app = App::new();
  app.theme().set_mode(Mode::Dark);
}
```
";

/// The board's document, its second page.
const PAGE_TWO: &str = "#### Heading 4

##### Heading 5

###### Heading 6

| Property | Type | Default |
| --- | --- | ---: |
| radius | f32 | 0.0 |
| backdrop | bool | false |
| tint | Color | none |

---

![A frosted panel over a photo](photo.png \"Figure 1. Frosted glass over a photo.\")

> [!NOTE]
> Blur is skipped when the radius is zero.

> [!TIP]
> Use backdrop blur for panels over busy content.

> [!WARNING]
> Large radii cost more on integrated GPUs.

> [!CAUTION]
> Blurring a video node disables direct scanout.

<details open>
<summary>Platform notes</summary>

On DirectX 12 the blur runs in two passes.

</details>

Press <kbd>Ctrl</kbd> <kbd>K</kbd> to search the docs.

Frame time stayed under 7 ms[^1], with a radius of 24[^2].

[^1]: Measured on a 4K display at 144 Hz.
[^2]: Radius is in logical pixels.
";

/// Where the tasks are among the blocks: the one the page writes a task's change into.
const TASKS: usize = 4;

/// Each block on its own: a title, a word of guidance, and its source.
const BLOCKS: [(&str, &str, &str); 11] = [
  (
    "Headings",
    "The headings of the `RichTextEditor` recipe, which an editor types in: 28 bold, 22, 18, 16, 14, and 12 in \
     the muted foreground.",
    "# Heading 1\n\n## Heading 2\n\n### Heading 3\n\n#### Heading 4\n\n##### Heading 5\n\n###### Heading 6\n",
  ),
  (
    "Quotes",
    "A bar of 3 at its start, its words in the muted foreground: the recipe's `Quote` and `QuoteMark`.",
    "> Blur is a tool for hierarchy, not decoration. Use it where depth helps the reader.\n",
  ),
  (
    "Code blocks",
    "`ui::CodeBlock`: a bar named by the language with the button that copies the code, the words of the language \
     in their colors; a line wider than the block scrolls sideways.",
    "```rust\nlet panel = Column::new()\n  .backdrop_blur(24.0) // the radius, in logical pixels\n  \
     .background(\"#ffffff80\");\n```\n",
  ),
  (
    "Lists",
    "Numbers at the end of a column of 18 in the muted foreground, the items 24 in; bullets of 5, a dot at the \
     first level and a ring under it.",
    "1. Add the blur feature flag\n2. Set a radius on the node\n3. Run the demo\n\n- Backdrop blur\n  - Follows \
     rounded clips\n  - Follows transforms\n- Subtree blur\n",
  ),
  (
    "Tasks",
    "The box an editor's checklist has: read only, unless the app takes the change of a task (`on_task_change`) \
     and writes it into its source, as this playground does. A task that is done is in the muted foreground.",
    "- [x] Blur a node and its subtree\n- [x] Blur what is painted behind\n- [ ] Animate the radius\n",
  ),
  (
    "Tables",
    "A box with corners of 6, its header on the bar's fill, every other row striped, a line between the \
     columns, each column aligned as its delimiter row says.",
    "| Property | Type | Default |\n| --- | :---: | ---: |\n| radius | f32 | 0.0 |\n| backdrop | bool | false |\n| \
     tint | Color | none |\n",
  ),
  (
    "The rule and an image",
    "A line of 1 in the border's color; an image that stands alone with its caption under it, here the box of its \
     place.",
    "Above the rule.\n\n---\n\n![Frosted glass over a photo](photo.png \"Figure 1. Frosted glass over a photo.\")\n",
  ),
  (
    "Admonitions",
    "GitHub's notes, `> [!NOTE]` and the rest: a callout with a bar, in the tone of its kind.",
    "> [!NOTE]\n> Blur is skipped when the radius is zero.\n\n> [!TIP]\n> Use backdrop blur for panels over busy \
     content.\n\n> [!IMPORTANT]\n> The radius is in logical pixels.\n\n> [!WARNING]\n> Large radii cost more on \
     integrated GPUs.\n\n> [!CAUTION]\n> Blurring a video node disables direct scanout.\n",
  ),
  (
    "Details",
    "A summary that opens and closes what it holds: `<details>` and `<summary>`, open to begin with where it says \
     `open`.",
    "<details>\n<summary>Platform notes</summary>\n\nOn DirectX 12 the blur runs in two passes.\n\n</details>\n",
  ),
  (
    "Footnotes",
    "A reference is its number, in the color of a link, and goes to its footnote; the footnotes stand at the end \
     under a short rule, each with the way back.",
    "Frame time stayed under 7 ms[^1], with a radius of 24[^2].\n\n[^1]: Measured on a 4K display at 144 \
     Hz.\n[^2]: Radius is in logical pixels.\n",
  ),
  (
    "In a sentence",
    "Code in `ui::InlineCode`'s box, keys in `ui::Kbd`'s, a link in the theme's mark of a link.",
    "Call `ctx.theme()` during render. Press <kbd>Ctrl</kbd> <kbd>K</kbd> to search. Text can be **bold**, \
     *italic*, ~~struck~~ or a [link](https://lurq.dev).\n",
  ),
];

/// The text of a page of prose: 15 at a line height of 1.65, over the recipe's 14 on rows of 18.
fn prose() -> TextStyle {
  TextStyle {
    font_size: 15.0,
    line_height: 1.65,
    ..TextStyle::default()
  }
}

/// `source` with its task at `index` checked or not: what an app writes back of a task's change.
fn with_task(source: &str, index: usize, checked: bool) -> String {
  let mut seen = 0;
  let mut lines: Vec<String> = Vec::new();
  for line in source.lines() {
    let trimmed = line.trim_start();
    let marker = ["- [ ] ", "- [x] ", "- [X] ", "* [ ] ", "* [x] "]
      .iter()
      .find(|marker| trimmed.starts_with(*marker));
    if let Some(marker) = marker {
      if seen == index {
        let indent = &line[..line.len() - trimmed.len()];
        let rest = &trimmed[marker.len()..];
        lines.push(format!("{indent}- [{}] {rest}", if checked { "x" } else { " " }));
        seen += 1;
        continue;
      }
      seen += 1;
    }
    lines.push(line.to_owned());
  }
  let mut out = lines.join("\n");
  if source.ends_with('\n') {
    out.push('\n');
  }
  out
}

pub struct MarkdownPage {
  frame: Frame,
  playground: Playground,
  source: Signal<String>,
  tasks: Signal<String>,
  selectable: Signal<bool>,
  fit_content: Signal<bool>,
  take_tasks: Signal<bool>,
}

impl MarkdownPage {
  /// The playground: the source beside the document it draws.
  fn play(&self, ctx: &mut Ctx) -> Element {
    let (selectable, fit_content, take_tasks) = (self.selectable.get(), self.fit_content.get(), self.take_tasks.get());
    let record = self.playground.recorder();
    let source = self.source.clone();
    let props = {
      let source = source.clone();
      move |text: String| {
        let mut props = MarkdownProps::styled(text, prose())
          .selectable(selectable)
          .fit_content(fit_content);
        if take_tasks {
          let (source, record) = (source.clone(), record.clone());
          props = props.on_task_change(move |index, checked| {
            source.update(|text| *text = with_task(text, index, checked));
            record(format!("on_task_change({index}, {checked})"));
          });
        }
        props
      }
    };
    // The source over the document: the document has the stage's whole width, as wide as a page of the board.
    // Both are built on the stage, in its theme, which is not the page's while the stage is in the other appearance.
    let scene = {
      let (props, source) = (props.clone(), source.clone());
      move |ctx: &mut Ctx| -> Element {
        let document = Markdown::mount(ctx, props(source.get()));
        Column::new()
          .width(FILL)
          .spacing(24.0)
          .align_items(Alignment::Stretch)
          .child(
            Textarea::new(source.clone())
              .label("Source")
              .rows(8, 14)
              .full_width(true)
              .style(lurq::ui::TextareaPart::Control, |s| {
                s.font_family(lurq::ui::FontFamily::Mono).font_size(12.0)
              }),
          )
          .child(Column::new().width(FILL).min_width(0.0).child(document))
          .into()
      }
    };

    let mut code = vec!["Markdown::mount(ctx, MarkdownProps::styled(source, prose)".to_owned()];
    if selectable {
      code.push("    .selectable(true)".to_owned());
    }
    if fit_content {
      code.push("    .fit_content(true)".to_owned());
    }
    if take_tasks {
      code.push("    .on_task_change(|index, checked| write_task(index, checked))".to_owned());
    }
    code.push(")".to_owned());
    let tree = vec![
      "document     the RichTextEditor recipe · gap 10 · text 15 / 1.65".to_owned(),
      "├─ heading   28/700 · 22/600 · 18 · 16 · 14 · 12 muted".to_owned(),
      "├─ list      item 24 in · number 18 · bullet 5 · task: box 14".to_owned(),
      "├─ table     radius 6 · header on the bar · stripes · column lines".to_owned(),
      "├─ note      callout with a bar, in its tone".to_owned(),
      "├─ details   summary on the bar · chevron · content padded 12".to_owned(),
      "└─ footnotes rule 120 · label in the link's color · the way back".to_owned(),
    ];
    let (to_selectable, to_fit, to_tasks, to_source) = (
      self.selectable.clone(),
      self.fit_content.clone(),
      self.take_tasks.clone(),
      self.source.clone(),
    );
    let make = {
      let props = props.clone();
      let source = source.clone();
      move || Element::from(props(source.get_untracked()))
    };
    self.playground.card(
      ctx,
      Spec {
        title: "Markdown",
        make: Arc::new(make),
        shown: Shown::built(scene),
        fill: true,
        forceable: false,
        facts: "the source over the document".to_owned(),
        event: "on_task_change",
        code,
        tree,
        controls: vec![
          flag("selectable", &self.selectable),
          flag("fit_content", &self.fit_content),
          divider(),
          flag("on_task_change", &self.take_tasks),
        ],
        changed: [selectable, fit_content, !take_tasks]
          .into_iter()
          .filter(|changed| *changed)
          .count(),
        reset: Arc::new(move || {
          to_selectable.set(true);
          to_fit.set(false);
          to_tasks.set(true);
          to_source.set(format!("{PAGE_ONE}\n{PAGE_TWO}"));
        }),
      },
    )
  }

  /// The board's document: two pages side by side, each 420 wide.
  fn board(ctx: &mut Ctx) -> Element {
    let page = |ctx: &mut Ctx, source: &str| -> Element {
      Column::new()
        .width(420.0)
        .max_width(FILL)
        .child(Markdown::mount(
          ctx,
          MarkdownProps::styled(source, prose()).selectable(true),
        ))
        .into()
    };
    let one = page(ctx, PAGE_ONE);
    let two = page(ctx, PAGE_TWO);
    // Side by side where the stage has room for both, the second under the first where it has not.
    Row::new()
      .width(FILL)
      .spacing(60.0)
      .wrap()
      .align_items(Alignment::Start)
      .child(one)
      .child(two)
      .into()
  }
}

impl Component for MarkdownPage {
  type Props = ();

  fn create(ctx: &mut Ctx) -> Self {
    Self {
      frame: Frame::new(ctx),
      playground: Playground::new(ctx, 0),
      source: ctx.signal(format!("{PAGE_ONE}\n{PAGE_TWO}")),
      tasks: ctx.signal(BLOCKS[TASKS].2.to_owned()),
      selectable: ctx.signal(true),
      fit_content: ctx.signal(false),
      take_tasks: ctx.signal(true),
    }
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let rows = [
      (
        "MarkdownProps::new",
        "(source)",
        "",
        "A document of the source, in the theme's text; `styled(source, style)` in another.",
      ),
      (
        "selectable",
        "bool",
        "false",
        "A drag selects across blocks, and a copy gives each block on its own line.",
      ),
      (
        "fit_content",
        "bool",
        "false",
        "The document is as wide as its widest block, at most its container's width.",
      ),
      (
        "on_task_change",
        "impl Fn(usize, bool)",
        "",
        "A task's box was pressed: its index among the tasks, and whether it is checked. Without it the boxes are \
         read only: they take neither the pointer nor the focus.",
      ),
      (
        "on_link_select / on_link_activate",
        "impl Fn(&MarkdownLink)",
        "",
        "A link was followed; a footnote's reference goes to its footnote on its own.",
      ),
      (
        "on_link_open_aside",
        "impl Fn(&MarkdownLink, &MouseEvent)",
        "",
        "A link asked for beside what is open, with the press: a middle click, or Ctrl (Cmd on macOS) with a click or          Enter. It is not followed; shift asks for a tab that is switched to.",
      ),
      (
        "code_blocks",
        "impl Fn(CodeBlock, &MarkdownCode) -> CodeBlock",
        "",
        "Gives each fenced code block what a CodeBlock has: `|block, code| block.bar_meta(..).fold(8)`.",
      ),
      (
        "highlights",
        "impl Into<Arc<[TextHighlight]>>",
        "",
        "Fills behind ranges of the rendered text (`rendered_text()`): a search's matches.",
      ),
      (
        "wiki_links",
        "impl Fn(&str) -> Option<String>",
        "none",
        "Reads `[[target]]` and `[[target|words]]` as links to the target, titled by what this gives it.",
      ),
      (
        "state",
        "(impl Into<Name>, bool)",
        "",
        "Puts the document in a state of the theme's `RichTextEditor` recipe: an editor in the same states looks \
         the same.",
      ),
      (
        "part_style / rules",
        "(part, impl FnOnce(PartStyle) -> PartStyle) / Arc<Recipe>",
        "",
        "Styles a part of that recipe for this document (`RichTextEditorPart`): a heading, a list, a quote, a \
         table, a mark of a sentence (`Strikethrough`, `InlineCode`).",
      ),
      (
        "theme",
        "ThemeMarkdown",
        "the theme's",
        "Deprecated. What the recipe has no part for: a link's looks under the pointer and with the focus, its \
         tooltip, a footnote's number, a picture's place.",
      ),
    ];
    let playground = self.play(ctx);
    let board = Self::board(ctx);
    let mut sections = vec![
      Section::new(
        "Playground",
        "The source over the document: type in the source and the document follows. Check a \
         task: the playground writes it into the source.",
        playground,
      ),
      Section::new(
        "The board's document",
        "Every block the board draws, on its two pages of 420.",
        self.frame.demo(
          0,
          board,
          "MarkdownProps::styled(source, prose)",
          &["Markdown::mount(ctx, MarkdownProps::styled(source, prose).selectable(true))"],
        ),
      ),
    ];
    for (index, (title, guidance, source)) in BLOCKS.iter().enumerate() {
      let props = if index == TASKS {
        let tasks = self.tasks.clone();
        MarkdownProps::styled(tasks.get(), prose()).on_task_change(move |index, checked| {
          tasks.update(|text| *text = with_task(text, index, checked));
        })
      } else {
        MarkdownProps::styled(*source, prose())
      };
      let shown = Column::new()
        .width(FILL)
        .max_width(560.0)
        .child(Markdown::mount(ctx, props.selectable(true)));
      let lines: Vec<&str> = source.lines().collect();
      sections.push(Section::new(
        title,
        guidance,
        self.frame.demo(
          index as u32 + 1,
          shown,
          lines.first().copied().unwrap_or_default(),
          &lines,
        ),
      ));
    }
    // The same tasks where the app takes no change: the boxes are read only.
    let read_only = Column::new().width(FILL).max_width(560.0).child(Markdown::mount(
      ctx,
      MarkdownProps::styled(BLOCKS[TASKS].2, prose()).selectable(true),
    ));
    sections.push(Section::new(
      "Tasks read only",
      "Without `on_task_change` a task's box takes neither the pointer nor the focus. It is the box an editor's \
       checklist has, read only or not: the recipe's `ChecklistMark`, and `ChecklistMarkChecked` over it for a \
       task that is done.",
      self.frame.demo(
        BLOCKS.len() as u32 + 3,
        read_only,
        "MarkdownProps::new(tasks)",
        &[
          "Markdown::mount(ctx, MarkdownProps::new(\"- [x] Blur a node and its subtree\\n- [ ] Animate the radius\\n\"))",
          "",
          "// A look of its own for the boxes, in every document and every editor:",
          "theme.patch_recipe::<RichTextEditor>(|rules| {",
          "    rules.base(RichTextEditorPart::ChecklistMark, |s| s.radius(7.0))",
          "});",
        ],
      ),
    ));
    // A checklist set tighter than the document's text: lines of 18, 4 apart, the other blocks as they are.
    let size = prose().font_size;
    let tight = Column::new().width(FILL).max_width(560.0).child(Markdown::mount(
      ctx,
      MarkdownProps::styled(BLOCKS[TASKS].2, prose())
        .part_style(lurq::ui::RichTextEditorPart::Checklist, move |s| {
          s.line_height(18.0 / size).gap(4.0)
        })
        .selectable(true),
    ));
    sections.push(Section::new(
      "A part styled for one document",
      "A document is drawn from the parts of the `RichTextEditor` recipe, and `part_style` styles one of them for \
       this document: here the `Checklist` part, whose `line_height` sets a task's lines, the box centered on the \
       first, and whose `gap` is the room between two tasks. The document's other blocks keep their lines. A \
       state of the recipe (`state`) puts the whole document in a look the theme names.",
      self.frame.demo(
        BLOCKS.len() as u32 + 4,
        tight,
        ".part_style(RichTextEditorPart::Checklist, ..)",
        &[
          "Markdown::mount(",
          "    ctx,",
          "    MarkdownProps::new(tasks)",
          "        // Lines of 18 in type of 15, 4 apart.",
          "        .part_style(RichTextEditorPart::Checklist, |s| s.line_height(18.0 / 15.0).gap(4.0)),",
          ")",
          "",
          "// The look the theme gives a brief, in a document and in an editor alike:",
          "MarkdownProps::new(brief).state(\"brief\", true)",
        ],
      ),
    ));
    // A proposal: what goes is struck and muted, and its code is smaller.
    const PROPOSAL: &str = "Reviews close in ~~30 days~~ 40 days from the day they open, and `review.close_after` \
                            is **the one setting** that says so.\n\n<details>\n<summary>Why 40</summary>\nThe \
                            last three cycles took 34, 37 and 39 days.\n</details>";
    let proposal = Column::new().width(FILL).max_width(560.0).child(Markdown::mount(
      ctx,
      MarkdownProps::styled(PROPOSAL, prose())
        .part_style(lurq::ui::RichTextEditorPart::Strikethrough, |s| {
          s.foreground(PaletteColor::MutedForeground)
        })
        .part_style(lurq::ui::RichTextEditorPart::InlineCode, |s| s.font_size(12.0))
        .selectable(true),
    ));
    sections.push(Section::new(
      "A mark styled for one document",
      "Each mark of a sentence has a part of the recipe too: `Bold`, `Italic`, `Underline`, `Strikethrough` and \
       `InlineCode` give its words a color and a type over the theme's mark. Here the struck words are muted and \
       the code is at 12, in this document alone; a rule of the theme for a state \
       (`recipe.state(\"proposal\", RichTextEditorPart::Strikethrough, ..)`) does it for every document and \
       editor in that state. The `<details>` block under it is written with no blank line after its summary, \
       as agents write it, and is read as one.",
      self.frame.demo(
        BLOCKS.len() as u32 + 5,
        proposal,
        ".part_style(RichTextEditorPart::Strikethrough, ..)",
        &[
          "Markdown::mount(",
          "    ctx,",
          "    MarkdownProps::new(proposal)",
          "        .part_style(RichTextEditorPart::Strikethrough, |s| s.foreground(PaletteColor::MutedForeground))",
          "        .part_style(RichTextEditorPart::InlineCode, |s| s.font_size(12.0)),",
          ")",
          "",
          "// For every proposal, read or edited: a rule of the theme, and the state on each.",
          "theme.patch_recipe::<RichTextEditor>(|rules| {",
          "    rules.state(\"proposal\", RichTextEditorPart::Strikethrough, |s| s.foreground(PaletteColor::MutedForeground))",
          "});",
          "MarkdownProps::new(proposal).state(\"proposal\", true)",
        ],
      ),
    ));
    // Pages that link to each other by wiki links, and a change marked with a tag after it.
    const LINKED: &str = "The plan is in [[/roadmap]]; ask [[/team|the team]] before you change it. A page that is                           gone is [[/drafts]].

Reviews close in 40 days <tag>changed later</tag> from the day                           they open.";
    let linked = MarkdownProps::styled(LINKED, prose())
      .selectable(true)
      .wiki_links(|target| match target {
        "/roadmap" => Some("Roadmap 2027".to_string()),
        _ => None,
      });
    let changed = linked.rendered_text();
    let highlights: Vec<TextHighlight> = changed
      .find("40 days")
      .map(|at| TextHighlight::new(at..at + "40 days".len(), PaletteColor::Highlight).radius(3.0))
      .into_iter()
      .collect();
    let pages = Column::new()
      .width(FILL)
      .max_width(560.0)
      .child(Markdown::mount(ctx, linked.highlights(highlights)));
    sections.push(Section::new(
      "Pages that link to each other",
      "With `wiki_links`, `[[/slug]]` is a link titled by the app (`Roadmap 2027`), or by the target where the app        has no title; `[[/slug|words]]` keeps its words. A press is a link's: `on_link_select`, or the router. A        range marked with `highlights` is followed by a tag, `<tag>changed later</tag>`, in a secondary badge's        box, as a key is in its own.",
      self.frame.demo(
        BLOCKS.len() as u32 + 2,
        pages,
        ".wiki_links(|target| title_of(target))",
        &[
          "MarkdownProps::new(\"The plan is in [[/roadmap]]; ask [[/team|the team]].\")",
          "    .wiki_links(|target| pages.title_of(target))",
          "    .on_link_select(|link| open_page(link.destination()))",
          "",
          "// A change, and a tag after it:",
          "MarkdownProps::new(\"Reviews close in 40 days <tag>changed later</tag> from the day they open.\")",
          "    .highlights([TextHighlight::new(changed, PaletteColor::Highlight)])",
        ],
      ),
    ));
    // The demo's Markdown page was this: a real document of some length, the repository's README, as it is.
    let readme = Column::new().width(FILL).max_width(720.0).child(Markdown::mount(
      ctx,
      MarkdownProps::styled(README, prose()).selectable(true),
    ));
    sections.push(Section::new(
      "A whole document",
      "The README of lurq's repository, read in when the gallery is built: a document of every day, with its \
       headings, lists, code and links, in the looks of the `RichTextEditor` recipe.",
      self.frame.demo(
        BLOCKS.len() as u32 + 1,
        readme,
        "include_str!(\"README.md\")",
        &[
          "const README: &str = include_str!(\"../../../../README.md\");",
          "",
          "Markdown::mount(ctx, MarkdownProps::styled(README, prose).selectable(true))",
        ],
      ),
    ));
    sections.push(Section::new(
      "Props",
      "What a document is given.",
      props_table(&rows, &["MarkdownProps::new"], self.frame.room()),
    ));
    self.frame.page(
      ctx,
      Header {
        breadcrumb: &["Components", "Data", "Markdown"],
        title: "Markdown",
        description: "A document of Markdown in the system's type and roles: headings, lists and tasks, tables, \
                      quotes and notes, code, details, images and footnotes.",
        import: Some("use lurq::components::{Markdown, MarkdownProps};"),
        status: Some("Beta"),
        since: Some("0.62"),
        source: file!(),
      },
      sections,
    )
  }
}

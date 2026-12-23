//! The page of the rich text editor: its playground, the board's document bound to a signal with the Markdown
//! it writes, a comment box with a few tools, a document with pictures in it, a checklist and a divider, link
//! triggers and wiki links, a document read in an editor that takes no change, its states, and a controller that
//! works it from outside.

use std::sync::{Arc, Mutex};

use lurq::{
  app::{
    component::Component,
    ctx::Ctx,
    events::ClipboardImage,
    theme::{MarkdownInlineStyle, PaletteColor},
  },
  components::{
    CellAlign, Column, InlineObject, MarkdownLinkPresentation, ParagraphKind, RichText, Row, TableChange,
    TextHighlight, TextMark,
  },
  core::Signal,
  images::ImageData,
  layout::Alignment,
  node::{CursorIcon, Element, TextColor},
  ui::{
    Button, ButtonSize, ButtonVariant, FontFamily, LinkOffer, LinkTrigger, Picture, RICH_TEXT_MAX_ROWS,
    RICH_TEXT_MIN_ROWS, RichTextController, RichTextEditor, RichTextEditorPart, RichTextTool, icons,
  },
};

use crate::{
  doc::{Frame, Header, Section},
  kit::{FILL, plain_block, props_table, quiet},
  playground::{Playground, Shown, Spec, divider, field, flag, prop},
};

/// The board's document.
const NOTES: &str = "## Release notes\n\nBackdrop blur now **follows rounded clips** and transforms.\n\n- Faster text \
                     shaping\n- Fixes for window teardown";

/// A document with a picture in a paragraph of its own and one among the words of a line.
const FIELD_NOTES: &str = "## Field notes\n\nThe lake at dusk, from the north shore:\n\n<img src=\"lake\" alt=\"The \
                           lake at dusk\" width=\"320\">\n\nA small one <img src=\"lake\" alt=\"the lake, small\" \
                           width=\"28\"> stands among the words of its line, and the row makes room for it.";

/// A checklist between two sections, and a numbered list.
const TASKS: &str = "### Acceptance\n\n- [x] The brief reads as it is edited\n- [ ] A divider between sections\n- [ ] \
                     Items closer than the blocks round them\n\n---\n\n### Steps\n\n1. Write the brief\n2. Check \
                     the items\n\n```rust\nfn main() {\n    brief::check();\n}\n```";

/// A page of a wiki that links others by wiki links: one shows its page's title, one words of its own.
const WIKI_PAGE: &str = "## Sprint 14\n\nStart at [[/onboarding]], then read [[/roadmap|the plan for the year]].\n\nType \
                         `[[` for a page, or `KON-` for a task.";

/// A page with a table that is edited: a head and three rows, a column aligned to its end.
const SERVICES: &str = "The services and where they listen:\n\n| Service | Owner | Port |\n|---|---|--:|\n| `api` | \
                        Ada | 8080 |\n| `web` | Grace | 3000 |\n| `jobs` | Linus | 9090 |\n\nRestart them after a \
                        change of a port.";

/// A page with a note, a `<details>` block and a footnote, each edited in place.
const NOTED: &str = "Deploys run from `main`[^1].\n\n> [!WARNING]\n> Restart **both** services after a change of a \
                     port.\n>\n> The old port stays open for a minute.\n\n> [!TIP]\n> `make deploy` does all of \
                     it.\n\n<details>\n<summary>What the script does</summary>\n\nIt builds the images and pushes \
                     them.\n\nThen it waits for the health check.\n\n</details>\n\n[^1]: A tag starts one too.";

/// A page of blocks in blocks: a list and code in a note, what an item holds, a table in a quote, a list in a
/// `<details>` block.
const NESTED: &str = "## Rolling a release out\n\n> [!IMPORTANT]\n> Before anything else:\n>\n> - freeze `main`\n> - \
                      tell the channel\n>   - and the on-call\n>\n> ```sh\n> make freeze\n> ```\n\n1. Build the \
                      images.\n\n   Each service has its own:\n\n   ```sh\n   make images\n   ```\n\n2. Push \
                      them.\n   - `api` first\n   - then `web`\n\n> What listens where:\n>\n> | Service | Port \
                      |\n> | --- | --- |\n> | `api` | 8080 |\n> | `web` | 3000 |\n\n<details>\n<summary>If it \
                      fails</summary>\n\n1. Roll back.\n2. Read the log:\n\n   > the last hundred lines are \
                      enough\n\n</details>";

/// A page with a table between its paragraphs, code in a cell and in a sentence.
const TABLED: &str = "The services and where they listen:\n\n| Service | Port |\n|---|---|\n| `api` | 8080 |\n| `web` \
                      | 3000 |\n\nSee `deploy/compose.yaml` (`ports`), and the table above.\n\n> [!WARNING]\n> Restart \
                      both after a change.\n\n- Deploy\n  - build the images\n  - push them\n- Check\n\nPress \
                      <kbd>Ctrl</kbd>+<kbd>R</kbd> to reload; the load is $n^2$ in the [services](/services \"All \
                      services\").";

/// A document as it is read: a link that is followed, one that goes nowhere, and a script longer than its fold.
const READ: &str = "## Deploy\n\nFollow [the runbook](/runbook) for a release; the page of [the old pipeline](/deleted-page) \
                    is gone. The script grew to eight lines in this version:\n\n```bash\nset -euo pipefail\ncargo \
                    build --release\ncargo test --workspace\n# the images\ndocker build -t app .\ndocker push \
                    app\nkubectl rollout restart deploy/app\nkubectl rollout status deploy/app\n```\n\nThen watch \
                    the board for a while.";

/// The pages of the wiki: their titles, slugs and where they are.
const PAGES: [(&str, &str, &str); 5] = [
  ("Onboarding", "/onboarding", "Team"),
  ("Roadmap 2027", "/roadmap", "Product"),
  ("Release notes", "/releases", "Product"),
  ("Design review", "/design-review", "Design"),
  ("On-call handbook", "/on-call", "Team"),
];

/// The title of a page of the wiki, by its slug.
fn page_title(target: &str) -> Option<String> {
  PAGES
    .iter()
    .find(|(_, slug, _)| *slug == target)
    .map(|(title, ..)| (*title).to_owned())
}

/// The tasks of the tracker whose number starts with what was typed after `KON-`.
fn tracker_tasks(typed: &str) -> Vec<LinkOffer> {
  [
    (12, "Fix the login form"),
    (14, "Wiki links in pages"),
    (127, "Faster search"),
    (131, "Dark mode icons"),
  ]
  .into_iter()
  .filter(|(number, _)| number.to_string().starts_with(typed))
  .map(|(number, title)| {
    LinkOffer::new(
      &format!("KON-{number} {title}"),
      &format!("https://tracker.example/KON-{number}"),
    )
    .text(&format!("KON-{number}"))
    .icon(icons::CHECK)
  })
  .collect()
}

/// The pictures pasted into the page's editors as pixels: a document names one `pasted-0`, `pasted-1`, by its
/// place here. An app would write them to its files; the gallery has none, and keeps them while it runs.
type Pasted = Arc<Mutex<Vec<ImageData>>>;

/// What the page's editors draw for a picture. The gallery has no files of its own, so its documents name the
/// page's lake or a picture that was pasted as pixels, and the pixels are painted; a picture the document names
/// by a path or an address (a file pasted from a file manager) is that file's, as the editor draws it unless
/// told. An app whose pictures are all files or addresses draws nothing itself.
fn painted(lake: &ImageData, pasted: &Pasted) -> impl Fn(&InlineObject) -> Element + Send + Sync + 'static {
  let (lake, pasted) = (lake.clone(), pasted.clone());
  move |picture| {
    let source = picture.source.as_ref();
    let kept = source
      .strip_prefix("pasted-")
      .and_then(|index| index.parse::<usize>().ok())
      .and_then(|index| pasted.lock().unwrap().get(index).cloned());
    let mut drawn = match kept {
      Some(pixels) => Picture::new(pixels),
      None if source == "lake" => Picture::new(lake.clone()),
      None if source.starts_with("http://") || source.starts_with("https://") => Picture::from_url(source),
      None => Picture::from_file(source),
    }
    .label(&picture.label);
    if let Some(width) = picture.width {
      drawn = drawn.width(width as f32);
    }
    drawn.into()
  }
}

/// What the page's editors do with a picture pasted as pixels, a screenshot: they keep it, and name it.
fn keeps(pasted: &Pasted) -> impl Fn(&ClipboardImage) -> Option<String> + Send + Sync + 'static {
  let pasted = pasted.clone();
  move |image| {
    let mut pasted = pasted.lock().unwrap();
    pasted.push(ImageData::from_rgba(
      image.rgba().to_vec(),
      image.width(),
      image.height(),
    ));
    Some(format!("pasted-{}", pasted.len() - 1))
  }
}

/// The rows an editor can be told to show at least, and at most: the selects of the playground.
const LEAST: [(&str, usize); 4] = [("2", 2), ("4", 4), ("6", 6), ("10", 10)];
const MOST: [(&str, usize); 4] = [("6", 6), ("10", 10), ("16", 16), ("24", 24)];

/// What is on a stage, one under another, as wide as the stage.
/// A paragraph, an empty block, and another paragraph.
fn with_an_empty_block() -> RichText {
  RichText::new(
    "A first paragraph.\n\nA third, after an empty one.",
    vec![],
    vec![ParagraphKind::Body; 3],
  )
}

fn stack() -> Column {
  Column::new().width(FILL).spacing(16.0).align_items(Alignment::Start)
}

pub struct RichTextEditorPage {
  frame: Frame,
  playground: Playground,
  value: Signal<RichText>,
  placeholder: Signal<String>,
  min_rows: Signal<usize>,
  max_rows: Signal<usize>,
  toolbar: Signal<bool>,
  footer: Signal<bool>,
  shortcuts: Signal<bool>,
  invalid: Signal<bool>,
  read_only: Signal<bool>,
  disabled: Signal<bool>,
  full_width: Signal<bool>,
  notes: Signal<RichText>,
  comment: Signal<RichText>,
  driven: Signal<RichText>,
  controller: RichTextController,
  /// The documents of the states: one empty, one the three other editors share.
  empty: Signal<RichText>,
  /// A document with an empty block, where the caret's says the block placeholder.
  blocks: Signal<RichText>,
  /// The same, where every empty block says it.
  every: Signal<RichText>,
  terms: Signal<RichText>,
  /// The document with pictures, what works its editor from outside, and the playground's.
  pictured: Signal<RichText>,
  picturing: RichTextController,
  playing: RichTextController,
  /// The checklist, with its divider, and the spacing a recipe gives its paragraphs.
  tasks: Signal<RichText>,
  /// The page of the wiki, and the target of the link last opened in it.
  wiki: Signal<RichText>,
  /// A page with a table and the blocks the editor keeps as they are written, and where its caret was last told
  /// to be.
  tabled: Signal<RichText>,
  /// A page with a note, a `<details>` block and a footnote, and whether it is read.
  noted: Signal<RichText>,
  noted_read: Signal<bool>,
  /// A page of blocks in blocks, and whether it is read.
  nested: Signal<RichText>,
  nested_read: Signal<bool>,
  /// A page whose table the app's buttons change, and what works its editor.
  services: Signal<RichText>,
  tabling: RichTextController,
  caret: Signal<String>,
  opened: Signal<String>,
  /// A document that is read in an editor that takes no change, whether it is read or edited now, and what it
  /// last told the app of a link.
  read: Signal<RichText>,
  reading: Signal<bool>,
  followed: Signal<String>,
  /// The page's picture, drawn once: the same pixels each render.
  lake: ImageData,
  pasted: Pasted,
}

impl RichTextEditorPage {
  /// The playground: the editor as the panel's props make it.
  fn play(&self, ctx: &mut Ctx) -> Element {
    let placeholder = self.placeholder.get();
    let (min_rows, max_rows) = (self.min_rows.get(), self.max_rows.get());
    let (toolbar, footer, shortcuts) = (self.toolbar.get(), self.footer.get(), self.shortcuts.get());
    let flags = [
      ("invalid", self.invalid.get()),
      ("read_only", self.read_only.get()),
      ("disabled", self.disabled.get()),
      ("full_width", self.full_width.get()),
    ];
    let plain = {
      let (value, placeholder) = (self.value.clone(), placeholder.clone());
      let set: Vec<bool> = flags.iter().map(|(_, set)| *set).collect();
      let (playing, lake, pasted) = (self.playing.clone(), self.lake.clone(), self.pasted.clone());
      move || {
        let insert = playing.clone();
        RichTextEditor::new(value.clone())
          // The image tool of the playground puts the page's lake in at the caret, and a screenshot is pasted.
          .controller(&playing)
          .picture(painted(&lake, &pasted))
          .on_paste_image(keeps(&pasted))
          .on_image(move || {
            insert.insert_object(&InlineObject::new(0, "lake").label("The lake at dusk").width(240));
          })
          .placeholder(&placeholder)
          .rows(min_rows, max_rows)
          .toolbar(toolbar)
          .footer(footer)
          .markdown_shortcuts(shortcuts)
          .invalid(set[0])
          .read_only(set[1])
          .disabled(set[2])
          .full_width(set[3])
      }
    };
    self.playground.watch(ctx, &self.value, |document| {
      format!("on_change({} words)", document.word_count())
    });
    {
      let plain = plain.clone();
      self.playground.window_shows(move |ctx| plain().mount(ctx));
    }

    let mut code = vec![
      "// value: Signal<RichText>".to_owned(),
      "RichTextEditor::new(value.clone())".to_owned(),
      "    .controller(&controller)".to_owned(),
      "    .on_image(move || { controller.insert_picture(\"photos/lake.jpg\", \"The lake at dusk\"); })".to_owned(),
      format!("    .placeholder({placeholder:?})"),
    ];
    if (min_rows, max_rows) != (RICH_TEXT_MIN_ROWS, RICH_TEXT_MAX_ROWS) {
      code.push(format!("    .rows({min_rows}, {max_rows})"));
    }
    for (name, on) in [
      ("toolbar", toolbar),
      ("footer", footer),
      ("markdown_shortcuts", shortcuts),
    ] {
      if !on {
        code.push(format!("    .{name}(false)"));
      }
    }
    for (flag, set) in flags {
      if set {
        code.push(format!("    .{flag}(true)"));
      }
    }
    code.push("    .mount(ctx)".to_owned());

    let held = self.value.get();
    let tree = vec![
      format!("root        {}", self.playground.measured()),
      "├─ toolbar   40 · muted · tools of 28, icons of 15".to_owned(),
      format!(
        "├─ content   {} paragraphs · body 14 on 1.3 · 10 between",
        held.paragraphs.len()
      ),
      format!("└─ footer    28 · {} words", held.word_count()),
    ];

    let (to_value, to_placeholder) = (self.value.clone(), self.placeholder.clone());
    let (to_min, to_max) = (self.min_rows.clone(), self.max_rows.clone());
    let on = [self.toolbar.clone(), self.footer.clone(), self.shortcuts.clone()];
    let off = [
      self.invalid.clone(),
      self.read_only.clone(),
      self.disabled.clone(),
      self.full_width.clone(),
    ];
    let (min, max) = (self.min_rows.clone(), self.max_rows.clone());
    let shown = self.playground.styled(plain().force(self.playground.forced()));
    let make = {
      let plain = plain.clone();
      move || plain().into()
    };
    self.playground.card(
      ctx,
      Spec {
        title: "Rich Text Editor",
        make: Arc::new(make),
        shown: Shown::built(move |ctx| shown.mount(ctx)),
        // As wide as the stage has room for, up to its own 560: a stage narrower than that holds it whole.
        fill: true,
        forceable: false,
        facts: format!("{} words", held.word_count()),
        event: "on_change",
        code,
        tree,
        controls: vec![
          prop("placeholder", "&str", field("placeholder", &self.placeholder)),
          prop(
            "rows: least",
            "usize",
            self.playground.select(0, &LEAST, &min_rows, move |rows| min.set(rows)),
          ),
          prop(
            "rows: most",
            "usize",
            self.playground.select(1, &MOST, &max_rows, move |rows| max.set(rows)),
          ),
          divider(),
          flag("toolbar", &self.toolbar),
          flag("footer", &self.footer),
          flag("markdown_shortcuts", &self.shortcuts),
          divider(),
          flag("invalid", &self.invalid),
          flag("read_only", &self.read_only),
          flag("disabled", &self.disabled),
          flag("full_width", &self.full_width),
        ],
        changed: [
          held != RichText::from_markdown(NOTES),
          placeholder != "Write the release notes",
          min_rows != RICH_TEXT_MIN_ROWS,
          max_rows != RICH_TEXT_MAX_ROWS,
          !toolbar,
          !footer,
          !shortcuts,
        ]
        .into_iter()
        .chain(flags.iter().map(|(_, set)| *set))
        .filter(|changed| *changed)
        .count(),
        reset: Arc::new(move || {
          to_value.set(RichText::from_markdown(NOTES));
          to_placeholder.set("Write the release notes".to_owned());
          to_min.set(RICH_TEXT_MIN_ROWS);
          to_max.set(RICH_TEXT_MAX_ROWS);
          for flag in &on {
            flag.set(true);
          }
          for flag in &off {
            flag.set(false);
          }
        }),
      },
    )
  }
}

impl Component for RichTextEditorPage {
  type Props = ();

  fn create(ctx: &mut Ctx) -> Self {
    Self {
      frame: Frame::new(ctx),
      playground: Playground::new(ctx, 2),
      value: ctx.signal(RichText::from_markdown(NOTES)),
      placeholder: ctx.signal("Write the release notes".to_owned()),
      min_rows: ctx.signal(RICH_TEXT_MIN_ROWS),
      max_rows: ctx.signal(RICH_TEXT_MAX_ROWS),
      toolbar: ctx.signal(true),
      footer: ctx.signal(true),
      shortcuts: ctx.signal(true),
      invalid: ctx.signal(false),
      read_only: ctx.signal(false),
      disabled: ctx.signal(false),
      full_width: ctx.signal(false),
      notes: ctx.signal(RichText::from_markdown(NOTES)),
      comment: ctx.signal(RichText::default()),
      driven: ctx.signal(RichText::plain("Select a word and press a button under the editor.")),
      controller: RichTextController::new(),
      empty: ctx.signal(RichText::default()),
      blocks: ctx.signal(with_an_empty_block()),
      every: ctx.signal(with_an_empty_block()),
      terms: ctx.signal(RichText::from_markdown(
        "### Terms\n\nBy using lurq you agree to *build something*.",
      )),
      pictured: ctx.signal(RichText::from_markdown(FIELD_NOTES)),
      tasks: ctx.signal(RichText::from_markdown(TASKS)),
      wiki: ctx.signal(RichText::from_markdown_with_wiki_links(WIKI_PAGE, page_title)),
      tabled: ctx.signal(RichText::from_markdown(TABLED)),
      noted: ctx.signal(RichText::from_markdown(NOTED)),
      noted_read: ctx.signal(false),
      nested: ctx.signal(RichText::from_markdown(NESTED)),
      nested_read: ctx.signal(false),
      services: ctx.signal(RichText::from_markdown(SERVICES)),
      tabling: RichTextController::new(),
      caret: ctx.signal(String::new()),
      opened: ctx.signal(String::new()),
      read: ctx.signal(RichText::from_markdown(READ)),
      reading: ctx.signal(true),
      followed: ctx.signal(String::new()),
      picturing: RichTextController::new(),
      playing: RichTextController::new(),
      lake: super::picture::lake(640, 480),
      pasted: Pasted::default(),
    }
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    // The board's document, and the Markdown the app would store for it.
    let markdown: Vec<String> = self.notes.get().to_markdown().lines().map(str::to_owned).collect();
    let live = stack()
      .child(
        RichTextEditor::new(self.notes.clone())
          .label("Release notes")
          // Every editor of the page takes a pasted picture, and draws it.
          .picture(painted(&self.lake, &self.pasted))
          .on_paste_image(keeps(&self.pasted))
          .mount(ctx),
      )
      .child(
        Column::new()
          .width(560.0)
          .max_width(FILL)
          .spacing(8.0)
          .child(quiet("document.to_markdown()", 12.0))
          .child(plain_block(&markdown)),
      );

    // A comment box: the marks, a list and a link, and no footer.
    let comment = self.comment.get();
    let comments = stack()
      .child(
        RichTextEditor::new(self.comment.clone())
          .placeholder("Leave a comment")
          .tools([
            RichTextTool::Bold,
            RichTextTool::Italic,
            RichTextTool::Code,
            RichTextTool::Bullet,
            RichTextTool::Link,
          ])
          .footer(false)
          .rows(3, 8)
          .picture(painted(&self.lake, &self.pasted))
          .on_paste_image(keeps(&self.pasted))
          .key("comment")
          .mount(ctx),
      )
      .child(quiet(
        &format!("{} words, {} marked runs", comment.word_count(), comment.spans.len()),
        12.0,
      ));

    // Pictures in the document: one alone in its paragraph, one among words, and a tool that puts another in.
    let pictured: Vec<String> = self.pictured.get().to_markdown().lines().map(str::to_owned).collect();
    let insert = self.picturing.clone();
    let pictures = stack()
      .child(
        RichTextEditor::new(self.pictured.clone())
          .label("Field notes")
          .controller(&self.picturing)
          .picture(painted(&self.lake, &self.pasted))
          .on_paste_image(keeps(&self.pasted))
          .on_image(move || {
            insert.insert_object(&InlineObject::new(0, "lake").label("The lake at dusk").width(160));
          })
          .rows(6, 20)
          .key("pictured")
          .mount(ctx),
      )
      .child(
        Column::new()
          .width(560.0)
          .max_width(FILL)
          .spacing(8.0)
          .child(quiet("document.to_markdown()", 12.0))
          .child(plain_block(&pictured)),
      );

    // A checklist and a divider, with the tools that put them in, and a recipe that spaces the paragraphs as a
    // document of Markdown is: items 6 apart, the numbers in the mono face, code in a sentence padded.
    let tasks: Vec<String> = self.tasks.get().to_markdown().lines().map(str::to_owned).collect();
    let checklists = stack()
      .child(
        RichTextEditor::new(self.tasks.clone())
          .label("Acceptance")
          .tools([
            RichTextTool::Style,
            RichTextTool::Bold,
            RichTextTool::Bullet,
            RichTextTool::Ordered,
            RichTextTool::Checklist,
            RichTextTool::Divider,
            RichTextTool::Code,
            RichTextTool::Undo,
            RichTextTool::Redo,
          ])
          .style(RichTextEditorPart::Bullet, |s| s.gap(6.0))
          .style(RichTextEditorPart::Ordered, |s| s.gap(6.0))
          .style(RichTextEditorPart::Checklist, |s| s.gap(6.0))
          .style(RichTextEditorPart::OrderedMark, |s| s.font_family(FontFamily::Mono))
          .style(RichTextEditorPart::InlineCode, |s| s.padding_x(4.0))
          .rows(6, 20)
          .key("tasks")
          .mount(ctx),
      )
      .child(
        Column::new()
          .width(560.0)
          .max_width(FILL)
          .spacing(8.0)
          .child(quiet("document.to_markdown()", 12.0))
          .child(plain_block(&tasks)),
      );

    // A table that is edited: its cells typed in, and the app's buttons adding and removing its rows and columns.
    let services: Vec<String> = self.services.get().to_markdown().lines().map(str::to_owned).collect();
    let place = self.tabling.caret_cell();
    let change = |label: &str, icon: &'static str, change: TableChange| {
      let controller = self.tabling.clone();
      Button::new(label)
        .icon(icon)
        .variant(ButtonVariant::Outline)
        .size(ButtonSize::Sm)
        .disabled(place.is_none())
        .focuses(&controller.input().element_ref())
        .on_click(move |_| {
          controller.change_table(change);
        })
    };
    let aligned = |label: &str, align: CellAlign| {
      let controller = self.tabling.clone();
      Button::new(label)
        .variant(ButtonVariant::Outline)
        .size(ButtonSize::Sm)
        .disabled(place.is_none())
        .focuses(&controller.input().element_ref())
        .on_click(move |_| {
          controller.change_table(TableChange::Align(align));
        })
    };
    let tables = stack()
      .child(
        RichTextEditor::new(self.services.clone())
          .label("Services")
          .controller(&self.tabling)
          .tools([
            RichTextTool::Bold,
            RichTextTool::Italic,
            RichTextTool::Code,
            RichTextTool::Table,
            RichTextTool::Undo,
            RichTextTool::Redo,
          ])
          .rows(6, 24)
          .key("tables")
          .mount(ctx),
      )
      .child(
        Row::new()
          .spacing(8.0)
          .wrap()
          .child(change("Row above", icons::ARROW_UP, TableChange::RowAbove))
          .child(change("Row below", icons::ARROW_DOWN, TableChange::RowBelow))
          .child(change("Column before", icons::ARROW_LEFT, TableChange::ColumnBefore))
          .child(change("Column after", icons::ARROW_RIGHT, TableChange::ColumnAfter))
          .child(change("Remove row", icons::MINUS, TableChange::RemoveRow))
          .child(change("Remove column", icons::MINUS, TableChange::RemoveColumn))
          .child(change("Remove table", icons::TRASH, TableChange::Remove)),
      )
      .child(
        Row::new()
          .spacing(8.0)
          .wrap()
          .child(aligned("Align start", CellAlign::Left))
          .child(aligned("Align center", CellAlign::Center))
          .child(aligned("Align end", CellAlign::Right)),
      )
      .child(quiet(
        &match place {
          Some(place) => format!(
            "caret_cell(): row {} of {}, column {} of {}",
            place.row + 1,
            place.rows,
            place.column + 1,
            place.columns
          ),
          None => "caret_cell(): None, the caret is in no cell".to_owned(),
        },
        12.0,
      ))
      .child(
        Column::new()
          .width(560.0)
          .max_width(FILL)
          .spacing(8.0)
          .child(quiet("document.to_markdown()", 12.0))
          .child(plain_block(&services)),
      );

    // A note, a `<details>` block and a footnote: edited in place, and the block folded where the page is read.
    let noted: Vec<String> = self.noted.get().to_markdown().lines().map(str::to_owned).collect();
    let noted_read = self.noted_read.get();
    let turn_noted = self.noted_read.clone();
    let notes_and_details = stack()
      .child(
        RichTextEditor::new(self.noted.clone())
          .label("Deploy")
          .read_only(noted_read)
          .toolbar(false)
          .rows(6, 28)
          .key("noted")
          .mount(ctx),
      )
      .child(
        Button::new(if noted_read { "Edit" } else { "Read" })
          .variant(ButtonVariant::Outline)
          .size(ButtonSize::Sm)
          .on_click(move |_| turn_noted.update(|read| *read = !*read)),
      )
      .child(
        Column::new()
          .width(560.0)
          .max_width(FILL)
          .spacing(8.0)
          .child(quiet("document.to_markdown()", 12.0))
          .child(plain_block(&noted)),
      );

    // Blocks in blocks: each is text of the editor, in the room the blocks round it leave.
    let nested: Vec<String> = self.nested.get().to_markdown().lines().map(str::to_owned).collect();
    let nested_read = self.nested_read.get();
    let turn_nested = self.nested_read.clone();
    let blocks_in_blocks = stack()
      .child(
        RichTextEditor::new(self.nested.clone())
          .label("Release")
          .read_only(nested_read)
          .toolbar(false)
          .rows(6, 40)
          .key("nested")
          .mount(ctx),
      )
      .child(
        Button::new(if nested_read { "Edit" } else { "Read" })
          .variant(ButtonVariant::Outline)
          .size(ButtonSize::Sm)
          .on_click(move |_| turn_nested.update(|read| *read = !*read)),
      )
      .child(
        Column::new()
          .width(560.0)
          .max_width(FILL)
          .spacing(8.0)
          .child(quiet("document.to_markdown()", 12.0))
          .child(plain_block(&nested)),
      );

    // A page with a table and blocks kept as they are written; where the caret is, as it is told.
    let written: Vec<String> = self.tabled.get().to_markdown().lines().map(str::to_owned).collect();
    let told = self.caret.clone();
    let tabled = stack()
      .child(
        RichTextEditor::new(self.tabled.clone())
          .label("Services")
          .on_caret(move |caret| {
            let selected = caret.selection.range();
            told.set(if selected.is_empty() {
              format!("on_caret: Ln {}, Col {}", caret.line, caret.column)
            } else {
              format!("on_caret: {} bytes selected", selected.len())
            });
          })
          .rows(6, 20)
          .key("tabled")
          .mount(ctx),
      )
      .child(quiet(&self.caret.get(), 12.0))
      .child(
        Column::new()
          .width(560.0)
          .max_width(FILL)
          .spacing(8.0)
          .child(quiet("document.to_markdown()", 12.0))
          .child(plain_block(&written)),
      );

    // A page of a wiki: `[[` links another page as a wiki link, `KON-` a task of the tracker by its number.
    let wiki: Vec<String> = self.wiki.get().to_markdown().lines().map(str::to_owned).collect();
    let opened = self.opened.clone();
    let pages: Vec<LinkOffer> = PAGES
      .iter()
      .map(|(title, slug, space)| LinkOffer::new(title, slug).icon(icons::FILE).description(space))
      .collect();
    let linking = stack()
      .child(
        RichTextEditor::new(self.wiki.clone())
          .label("Sprint 14")
          .wiki_links(page_title)
          .link_trigger(LinkTrigger::new("[[", pages).wiki(true).spaces(true))
          .link_trigger(LinkTrigger::new("KON-", tracker_tasks))
          .on_link_click(move |target| opened.set(target.to_owned()))
          .rows(5, 12)
          .key("wiki")
          .mount(ctx),
      )
      .child(quiet(
        &match self.opened.get() {
          opened if opened.is_empty() => "Ctrl+click a link: the app is told its target".to_owned(),
          opened => format!("on_link_click(\"{opened}\")"),
        },
        12.0,
      ))
      .child(
        Column::new()
          .width(560.0)
          .max_width(FILL)
          .spacing(8.0)
          .child(quiet("document.to_markdown()", 12.0))
          .child(plain_block(&wiki)),
      );

    // A document that is read: the editor that takes no change, where a `Markdown` would stand, with what a
    // document has. Its links are followed by a plain press, one of them in the look of a link that goes nowhere;
    // its script is a code card, folded; and the words another version changed are marked.
    let read_only = self.reading.get();
    let (follow, aside, turn) = (self.followed.clone(), self.followed.clone(), self.reading.clone());
    let changed: Vec<TextHighlight> = self
      .read
      .with(|document| document.text.find("eight lines").map(|at| at..at + "eight lines".len()))
      .map(|range| {
        TextHighlight::new(range, PaletteColor::Highlight)
          .radius(3.0)
          .padding(2.0, 0.0)
      })
      .into_iter()
      .collect();
    let reading = stack()
      .child(
        RichTextEditor::new(self.read.clone())
          .label("Deploy")
          .read_only(read_only)
          .toolbar(!read_only)
          .footer(false)
          .on_link_click(move |target| follow.set(format!("on_link_click(\"{target}\")")))
          .on_link_open_aside(move |link, press| {
            aside.set(format!(
              "on_link_open_aside(\"{}\"), shift: {}",
              link.destination(),
              press.shift
            ))
          })
          .link_presentation(|link| {
            if link.destination() != "/deleted-page" {
              return MarkdownLinkPresentation::link();
            }
            let mut muted = MarkdownInlineStyle::new();
            muted.text.color = Some(TextColor::Palette(PaletteColor::MutedForeground));
            MarkdownLinkPresentation::link()
              .style(muted)
              .tooltip("This page was deleted")
              .cursor(CursorIcon::Default)
              .pointer_only()
          })
          .code_blocks(|block, code| {
            block
              .title(if code.language == Some("bash") { "Bash" } else { "Code" })
              .bar_meta(&format!("{} lines", code.lines()))
              .fold(4)
              .show_all_text(&format!("Show all {} lines", code.lines()))
          })
          .highlights(changed)
          .rows(6, 28)
          .key("read")
          .mount(ctx),
      )
      .child(quiet(
        &match self.followed.get() {
          told if told.is_empty() => {
            "press a link: a plain press follows it, a middle press or Ctrl with a press asks for it beside".to_owned()
          }
          told => told,
        },
        12.0,
      ))
      .child(
        Button::new(if read_only { "Edit" } else { "Done" })
          .variant(ButtonVariant::Outline)
          .size(ButtonSize::Sm)
          .on_click(move |_| turn.update(|reading| *reading = !*reading)),
      );

    let fixed = || self.terms.clone();
    let states = stack()
      .child(
        RichTextEditor::new(self.empty.clone())
          .placeholder("Write the release notes")
          .rows(2, 6)
          .key("empty")
          .mount(ctx),
      )
      .child(quiet("empty: its placeholder", 12.0))
      .child(
        RichTextEditor::new(fixed())
          .read_only(true)
          .rows(2, 6)
          .key("read-only")
          .mount(ctx),
      )
      .child(quiet("read only", 12.0))
      .child(
        RichTextEditor::new(fixed())
          .invalid(true)
          .rows(2, 6)
          .key("invalid")
          .mount(ctx),
      )
      .child(quiet("invalid", 12.0))
      .child(
        RichTextEditor::new(fixed())
          .disabled(true)
          .rows(2, 6)
          .key("disabled")
          .mount(ctx),
      )
      .child(quiet("disabled", 12.0));

    // An empty block says what a person can do in it: the one the caret is in, or each of them.
    let blocks = stack()
      .child(
        RichTextEditor::new(self.blocks.clone())
          .block_placeholder("Type / for blocks")
          .toolbar(false)
          .rows(4, 8)
          .key("blocks")
          .mount(ctx),
      )
      .child(quiet(
        "the block the caret is in: put it on the empty line, or press Enter",
        12.0,
      ))
      .child(
        RichTextEditor::new(self.every.clone())
          .block_placeholder("Type / for blocks")
          .block_placeholder_in_every_empty_block(true)
          .toolbar(false)
          .rows(4, 8)
          .key("every")
          .mount(ctx),
      )
      .child(quiet("every empty block, with the focus or without it", 12.0));

    // Worked from outside: the app's buttons run the commands a tool runs.
    let command = |label: &str, icon: &'static str, run: fn(&RichTextController)| {
      let controller = self.controller.clone();
      Button::new(label)
        .icon(icon)
        .variant(ButtonVariant::Outline)
        .size(ButtonSize::Sm)
        .focuses(&controller.input().element_ref())
        .on_click(move |_| run(&controller))
    };
    let driven = stack()
      .child(
        RichTextEditor::new(self.driven.clone())
          .controller(&self.controller)
          .toolbar(false)
          .rows(3, 8)
          .picture(painted(&self.lake, &self.pasted))
          .on_paste_image(keeps(&self.pasted))
          .key("driven")
          .mount(ctx),
      )
      .child(
        Row::new()
          .width(FILL)
          .spacing(8.0)
          .wrap()
          .child(command("Bold", icons::BOLD, |editor| {
            editor.toggle_mark(TextMark::Bold);
          }))
          .child(command("Heading", icons::TEXT_CURSOR, |editor| {
            editor.toggle_paragraphs(ParagraphKind::Heading(2));
          }))
          .child(command("Link to the docs", icons::LINK, |editor| {
            editor.insert_link("the docs", "https://ivanzaida.github.io/lurq/");
          }))
          .child(command("Undo", icons::UNDO, |editor| {
            editor.undo();
          })),
      );

    let props = [
      (
        "value",
        "Signal<RichText>",
        "",
        "The document: its text, the marks over it and what each paragraph is. `controlled(value, on_change)` \
         for one the app holds.",
      ),
      (
        "on_change",
        "impl Fn(&RichText)",
        "",
        "Called with the document after each change a person makes, the signal set first. Not when the app sets it.",
      ),
      (
        "placeholder",
        "&str",
        "",
        "What the box shows while it holds nothing, in the muted foreground.",
      ),
      (
        "rows",
        "(usize, usize)",
        "6, 16",
        "The rows of body text the box shows at least, and at most before its text scrolls inside it.",
      ),
      (
        "keep_selection",
        "bool",
        "false",
        "Its selection stays painted, at half its opacity, while another element has the focus: a toolbar of the \
         app's over the selected words.",
      ),
      (
        "tools",
        "impl IntoIterator<Item = RichTextTool>",
        "all but Image, Checklist, Divider",
        "The tools of the bar, in order; a line stands between two groups, and the history is at the end.          Checklist and Divider are the app's to name.",
      ),
      (
        "toolbar",
        "bool",
        "true",
        "Whether the editor has its bar. Without it the keys still format.",
      ),
      (
        "footer",
        "bool",
        "true",
        "Whether the editor has the row that says Markdown shortcuts are on and counts the words.",
      ),
      (
        "markdown_shortcuts",
        "bool",
        "true",
        "Whether `## `, `- `, `1. `, `> ` and `**bold**` become what they say as they are typed.",
      ),
      (
        "code_bar_label",
        "impl Fn(&str) -> String",
        "the fence's word",
        "What the bar over a block of code says for its language: Bash for `bash`. The document keeps the word.",
      ),
      (
        "link_trigger",
        "LinkTrigger",
        "",
        "A string that opens a list of links as it is typed (`[[`, `KON-`): a list narrowed by what follows it, or \
         a function of it. Its choice is a link, a wiki link where the trigger or the offer says so.",
      ),
      (
        "wiki_links",
        "impl Fn(&str) -> Option<String>",
        "",
        "Turns wiki links on, with the title of a target: pasted Markdown's `[[target]]` is a link. A document is \
         read with them by `RichText::from_markdown_with_wiki_links`.",
      ),
      (
        "on_caret",
        "impl Fn(&CaretInfo)",
        "",
        "Told where the caret is each time it moves or the selection changes while the editor has the focus: by \
         the mouse, a key, a tool or the controller.",
      ),
      (
        "on_link_click",
        "impl Fn(&str)",
        "",
        "Called with a link's target when it is followed: by a click with Ctrl held (Cmd on a Mac), and, read only, \
         by a plain press or Enter on the link, which is then a stop of Tab.",
      ),
      (
        "on_link_open_aside",
        "impl Fn(&MarkdownLink, &MouseEvent)",
        "",
        "Read only: a middle press, or a press or Enter with Ctrl (Cmd) or Shift, asks for the link beside what is \
         open, with its press, in place of following it.",
      ),
      (
        "link_presentation",
        "impl Fn(&MarkdownLink) -> MarkdownLinkPresentation",
        "the theme's link",
        "How each link is shown, by its target, as a `Markdown` document's is: its style, and, read only, its \
         hovered and focused looks, its tooltip, its cursor and whether it is a stop of Tab.",
      ),
      (
        "code_blocks",
        "impl Fn(CodeBlock, &MarkdownCode) -> CodeBlock",
        "",
        "Draws each block of code as the `CodeBlock` it answers with: its frame, its bar with its meta and its copy \
         button, its row height and its tokens' colors; read only, its fold.",
      ),
      (
        "highlights",
        "impl Into<Arc<[TextHighlight]>>",
        "",
        "Fills behind ranges of the text, in bytes of it: under the glyphs and under the selection.",
      ),
      (
        "on_image",
        "impl Fn()",
        "",
        "What the image tool does; with it the bar has the tool. The app asks for a picture and puts it in with \
         the controller's `insert_picture(source, label)`.",
      ),
      (
        "on_paste_image",
        "impl Fn(&ClipboardImage) -> Option<String>",
        "",
        "What is done with a picture pasted as pixels, a screenshot: the app keeps the pixels and answers with the \
         source the document names them by. Without it a paste of pixels does nothing.",
      ),
      (
        "picture",
        "impl Fn(&InlineObject) -> Element",
        "a Picture of the source",
        "What is drawn for a picture of the document: given its source, its label and its width. Unless told, a \
         `Picture` of the file or the address the source names.",
      ),
      (
        "controller",
        "&RichTextController",
        "",
        "The app's handle on the editor: the commands of its tools, run from outside it.",
      ),
      (
        "invalid",
        "bool",
        "false",
        "What it holds is wrong: its edge is the destructive color. Also `warning` and `valid`.",
      ),
      (
        "read_only",
        "bool",
        "false",
        "It can be read, selected and copied, and not changed: it shows its document as a `Markdown` draws it, \
         by the same code, and its tools take no input.",
      ),
      (
        "reveal_on_focus",
        "RevealOnFocus",
        "WithKeyboard",
        "When a focus the app gives it scrolls it into view: `WithKeyboard`, only while the on-screen keyboard \
         is up, so an editor taller than its page stays where it is read; `Always`; `Never`. Tab shows it \
         whatever this says.",
      ),
      ("disabled", "bool", "false", "Half the opacity; it takes no input."),
      (
        "focusable",
        "bool",
        "true",
        "False: nothing of it takes the focus, by a press, Tab, the arrows or a request, and a press still \
         does what it did and leaves the focus where it was.",
      ),
      (
        "full_width",
        "bool",
        "false",
        "As wide as what holds it, in place of 560.",
      ),
      (
        "label",
        "&str",
        "",
        "What it is called, to what reads the tree. Each tool's name is `bold_label`, `link_label` and so on.",
      ),
      (
        "name",
        "impl Into<Arc<str>>",
        "",
        "The name its document has in the form it is in: its value there is the document as Markdown.",
      ),
      (
        "count_text",
        "impl Fn(usize) -> String",
        "\"{n} words\"",
        "What the footer says of the count of words. `shortcuts_text` is what it says of the shortcuts.",
      ),
    ];
    let playground = self.play(ctx);
    self.frame.page(
      ctx,
      Header {
        breadcrumb: &["Components", "Inputs", "Rich Text Editor"],
        title: "Rich Text Editor",
        description: "Formatted text typed into a box, under a bar of the tools that format it: headings, lists, \
                      quotes and code, and bold, italic, underlined, struck, code and linked words. Its value reads \
                      from Markdown and writes it.",
        import: Some("use lurq::{components::RichText, ui::RichTextEditor};"),
        status: Some("New"),
        since: Some("0.63"),
        source: file!(),
      },
      vec![
        Section::new(
          "Playground",
          "Every prop of RichTextEditor is a control on the right. The editor on the stage is live: select words \
           and press a tool or Ctrl+B, type `## ` at the start of a paragraph, `**bold**` in the middle of one.",
          playground,
        ),
        Section::new(
          "Rich Text Editor",
          "The board's document, bound to a signal of the page. A tool works on the selection, and the bar shows \
           what the selection is. Under the editor is the Markdown the app would store for it. A copy keeps the \
           formatting: the clipboard is given the Markdown, and a paste of Markdown into an editor, of this app or \
           of another, comes back with its marks and kinds. Ctrl+K in the text is a link, not the gallery's search.",
          self.frame.demo(
            0,
            live,
            "RichTextEditor::new(notes.clone()).mount(ctx)",
            &[
              "// notes: Signal<RichText>, kept by the page",
              "let notes = ctx.signal(RichText::from_markdown(",
              "    \"## Release notes\\n\\nBackdrop blur now **follows rounded clips** and transforms.\\n\\n\\",
              "     - Faster text shaping\\n- Fixes for window teardown\",",
              "));",
              "RichTextEditor::new(notes.clone()).label(\"Release notes\").mount(ctx)",
              "",
              "// What the app stores.",
              "notes.get().to_markdown()",
            ],
          ),
        ),
        Section::new(
          "Tools",
          "The app names the tools of the bar. A comment box has the marks, a list and a link, and no footer.",
          self.frame.demo(
            1,
            comments,
            ".tools([RichTextTool::Bold, ..]).footer(false)",
            &[
              "RichTextEditor::new(comment.clone())",
              "    .placeholder(\"Leave a comment\")",
              "    .tools([",
              "        RichTextTool::Bold,",
              "        RichTextTool::Italic,",
              "        RichTextTool::Code,",
              "        RichTextTool::Bullet,",
              "        RichTextTool::Link,",
              "    ])",
              "    .footer(false)",
              "    .rows(3, 8)",
              "    .mount(ctx)",
            ],
          ),
        ),
        Section::new(
          "Pictures",
          "A picture is a character of the document: the caret goes past it, a press selects it, Backspace after \
           it selects it and the next deletes it, and it is copied and pasted with the words around it. A \
           selected picture has a handle on its corner: drag it to make the picture wider or narrower. A \
           screenshot pasted here goes in as a picture too: the page keeps its pixels while it runs, where an app \
           would write a file. One alone \
           in its paragraph and one among words are both in rows of the text, each row as high as it needs. The \
           image tool runs the app's handler, which puts a picture in at the caret; undo takes it back. Markdown \
           writes a picture as an image, and as a tag where it has a width.",
          self.frame.demo(
            4,
            pictures,
            "controller.insert_picture(source, label)",
            &[
              "// controller: RichTextController, kept by the page",
              "RichTextEditor::new(notes.clone())",
              "    .controller(&controller)",
              "    // The app asks for a file, and puts the one chosen in at the caret.",
              "    .on_image(move || { controller.insert_picture(\"photos/lake.jpg\", \"The lake at dusk\"); })",
              "    .mount(ctx)",
              "",
              "// A screenshot pasted: the app keeps the pixels and says what the document calls them.",
              "RichTextEditor::new(notes.clone())",
              "    .on_paste_image(|image| { let path = save(image.to_png().ok()?)?; Some(path) })",
              "",
              "// A picture that is no file and no address is drawn by the app.",
              "RichTextEditor::new(notes.clone())",
              "    .picture(|picture| Picture::from_resource(&picture.source).label(&picture.label).into())",
              "",
              "// What the app stores.",
              "notes.get().to_markdown()",
            ],
          ),
        ),
        Section::new(
          "Tables",
          "A table of a document is edited in place: a cell is a paragraph of the text, so the caret, the \
           selection, the undo and a mark go through a table as through any text. Tab goes to the next cell and \
           Shift+Tab to the one before; Tab in the last cell adds a row. Enter goes to the cell under, and from \
           the last row to the paragraph after the table. Up and Down stay in the column. A table stays whole: \
           Backspace at the start of a cell removes nothing, a selection through cells clears them and keeps them, \
           and a table selected whole goes with the selection. Its columns are of one width and fill the editor's. \
           The tool of a table is not on the bar unless the app names it; an app's buttons or its `/` menu run \
           `insert_table` and `change_table`, and `caret_cell` says where the caret is. A table no one changed is \
           written back as it was written, a changed one as `| a | b |` under `| --- | --: |`.",
          self.frame.demo(
            10,
            tables,
            ".tools([.., RichTextTool::Table]) / controller.change_table(..)",
            &[
              "let page = ctx.signal(RichText::from_markdown(\"| Service | Owner | Port |\\n|---|---|--:|\\n| `api` | Ada | 8080 |\"));",
              "RichTextEditor::new(page.clone())",
              "    .controller(&controller)",
              "    .tools([RichTextTool::Bold, RichTextTool::Code, RichTextTool::Table, RichTextTool::Undo])",
              "    .mount(ctx)",
              "",
              "// A table of a head and two rows, three columns, after the caret's paragraph.",
              "controller.insert_table(3, 3);",
              "",
              "// By the cell the caret is in.",
              "controller.change_table(TableChange::RowBelow);",
              "controller.change_table(TableChange::ColumnAfter);",
              "controller.change_table(TableChange::Align(CellAlign::Right));",
              "controller.change_table(TableChange::RemoveRow);",
              "",
              "// Where the caret is in its table: `None` outside one.",
              "if let Some(place) = controller.caret_cell() {",
              "    status.set(format!(\"row {} of {}\", place.row + 1, place.rows));",
              "}",
            ],
          ),
        ),
        Section::new(
          "Notes, details and footnotes",
          "A note (`> [!WARNING]`), a `<details>` block and a footnote are text of the editor, each a kind of \
           paragraph: a note under its title, in the color of its sort; a block's summary with its chevron, and \
           what the block holds under it; a footnote after its label. Enter goes on in a note or a block, and in \
           an empty paragraph of one ends it, as Backspace at its start does. `[!NOTE]` and a space at the start \
           of a quote's paragraph makes it a note, `<details>` and a space a summary, `[^1]:` and a space the \
           footnote 1, and `[^1]` in a sentence refers to it. While the editor is edited every block is shown \
           open, and a press on its chevron turns what the document says (`<details open>`). Read, a block is \
           folded until a press opens it, and the press changes nothing of the document.",
          self.frame.demo(
            11,
            notes_and_details,
            ".read_only(reading)",
            &[
              "let page = ctx.signal(RichText::from_markdown(\"> [!WARNING]\\n> Restart both services.\"));",
              "RichTextEditor::new(page.clone()).read_only(reading).mount(ctx)",
              "",
              "// From an app's `/` menu.",
              "controller.set_paragraphs(ParagraphKind::Note(NoteKind::Tip));",
              "controller.set_paragraphs(ParagraphKind::Summary { open: false });",
              "controller.set_paragraphs(ParagraphKind::footnote(\"1\"));",
              "",
              "// What the app stores.",
              "page.get().to_markdown()",
            ],
          ),
        ),
        Section::new(
          "Blocks in blocks",
          "A block holds blocks: a list and code in a note, a quote in a quote, a table in a quote, a list in a \
           `<details>` block, and under an item of a list what it holds besides its first paragraph. Each \
           paragraph says the blocks it stands in beside what it is (`ParagraphKind::within`), and is laid out in \
           the room they leave: one bar down a quote, one fill behind a note, one edge round a `<details>` \
           block, whatever they hold. Enter goes on where the caret is; in an empty paragraph, and Backspace at \
           the start of one, the paragraph leaves the innermost block first: an item of a list in a quote is a \
           paragraph of the quote, and then body text. A mark typed in a block (`- `, `## `, `> `) makes a block \
           of it, and the tools of the bar make and take away items and headings where the paragraphs stand. A \
           block of math (`$$`) and a block of HTML are their lines, edited as they are written.",
          self.frame.demo(
            12,
            blocks_in_blocks,
            "ParagraphKind::within(..)",
            &[
              "let page = ctx.signal(RichText::from_markdown(\"> [!TIP]\\n> Run:\\n>\\n> - `make`\"));",
              "RichTextEditor::new(page.clone()).mount(ctx)",
              "",
              "// An item of a list in the quote the caret is in.",
              "controller.set_paragraph_leaves(ParagraphKind::bullet());",
              "// Or said whole: an item in a note.",
              "let note = [Container::Note(NoteKind::Tip)];",
              "controller.set_paragraphs(ParagraphKind::within(&note, ParagraphKind::bullet()));",
              "",
              "// What the app stores.",
              "page.get().to_markdown()",
            ],
          ),
        ),
        Section::new(
          "What it keeps",
          "A block the editor does not write back as the same block is kept as it is written: two quotes one \
           after the other, which it would write as one, the definition of a link no link uses. It is a block of \
           its own that the editor draws as a document does and does not take apart, which Markdown writes back \
           as it was; an edit around it keeps it. A table, a note, a list in an item, a key, math in a sentence \
           and a link's title stay text it edits, written back as they were. \
           `RichText::keeps(source)` says whether a document is kept whole. `on_caret` is told each move of the \
           caret and change of the selection, by the mouse or a key: what a bar of the app's that floats over the \
           selection is drawn again on.",
          self.frame.demo(
            8,
            tabled,
            ".on_caret(|caret| ..)",
            &[
              "let page = ctx.signal(RichText::from_markdown(\"| Service | Port |\\n|---|---|\\n| `api` | 8080 |\"));",
              "RichTextEditor::new(page.clone())",
              "    .on_caret(move |caret| bar.place(controller.input().selection_bounds()))",
              "    .mount(ctx)",
              "",
              "// What the app stores: the note and the table as they were written.",
              "page.get().to_markdown()",
              "",
              "// Whether a stored document is written back the same.",
              "RichText::keeps(&source)",
            ],
          ),
        ),
        Section::new(
          "Checklists and dividers",
          "An item of a checklist has a box before it: a press on the box checks it, and so does Ctrl+Enter in the \
           item. `[ ] ` at the start of a paragraph makes it an item, `[x] ` a checked one, and three hyphens and \
           Enter a divider. Tab moves an item of any list one list in, under the item before it, and Shift+Tab \
           out; Enter in an empty item in an item, and Backspace at its start, take it out too. Shift+Enter breaks \
           the line in its paragraph or item. `5. ` starts a list counted from 5. The tools of a checklist and of a divider are not on the bar unless the app names them; \
           an app's `/` menu runs `set_paragraphs` and `insert_divider`. Markdown writes them as `- [x]` and `---`. \
           Here a recipe also puts the items of a list 6 apart, closer than the blocks round them, the numbers in \
           the mono face, and room round code in a sentence.",
          self.frame.demo(
            5,
            checklists,
            ".tools([.., RichTextTool::Checklist, RichTextTool::Divider])",
            &[
              "RichTextEditor::new(tasks.clone())",
              "    .tools([",
              "        RichTextTool::Style,",
              "        RichTextTool::Bullet,",
              "        RichTextTool::Checklist,",
              "        RichTextTool::Divider,",
              "        RichTextTool::Undo,",
              "    ])",
              "    // The items of a list 6 apart, the numbers in the mono face.",
              "    .style(RichTextEditorPart::Bullet, |s| s.gap(6.0))",
              "    .style(RichTextEditorPart::Checklist, |s| s.gap(6.0))",
              "    .style(RichTextEditorPart::OrderedMark, |s| s.font_family(FontFamily::Mono))",
              "    .style(RichTextEditorPart::InlineCode, |s| s.padding_x(4.0))",
              "    .mount(ctx)",
              "",
              "// A `/` menu of the app.",
              "controller.set_paragraphs(ParagraphKind::Checklist { checked: false });",
              "controller.insert_divider();",
            ],
          ),
        ),
        Section::new(
          "Link triggers and wiki links",
          "A trigger typed opens a list of links under it, narrowed by what is typed after it: `[[` the pages of a \
           wiki, `KON-` the tasks of a tracker the app finds by their number. Up and Down move the offer, Enter or \
           Tab or a click chooses it, Escape puts the list away. The choice is a link in place of what was typed, \
           one step of the undo. The page's links are wiki links: read from `[[/onboarding]]` with the title the \
           app gives the page, or with words of their own, and written back as they were read. Words a person \
           changes are written with the link, `[[/onboarding|their words]]`.",
          self.frame.demo(
            7,
            linking,
            ".link_trigger(LinkTrigger::new(\"[[\", pages).wiki(true))",
            &[
              "// The page, read with the titles of the pages its wiki links go to.",
              "let page = ctx.signal(RichText::from_markdown_with_wiki_links(&source, page_title));",
              "",
              "let pages: Vec<LinkOffer> = wiki_pages",
              "    .iter()",
              "    .map(|page| LinkOffer::new(&page.title, &page.slug).icon(icons::FILE).description(&page.space))",
              "    .collect();",
              "RichTextEditor::new(page.clone())",
              "    .wiki_links(page_title)",
              "    .link_trigger(LinkTrigger::new(\"[[\", pages).wiki(true).spaces(true))",
              "    .link_trigger(LinkTrigger::new(\"KON-\", |typed: &str| tracker.find(typed)))",
              "    .on_link_click(|target| open(target))",
              "    .mount(ctx)",
              "",
              "// What the app stores: `[[/onboarding]]` stays a wiki link.",
              "page.get().to_markdown()",
            ],
          ),
        ),
        Section::new(
          "Read as a document",
          "An editor that takes no change shows its document as a `Markdown` draws it, by the same code and from \
           the same recipe: press Edit, and the editor takes changes, with the caret where the document was \
           pressed and its steps of undo as they were. Read, a link is followed by a plain press and is a stop of Tab that Enter follows; a middle \
           press, or Ctrl or Shift with a press, asks for it beside what is open. `link_presentation` gives a \
           link the look of its target: the one that goes nowhere is muted, says why in a tooltip, and is no stop \
           of Tab. A block of code is a `CodeBlock`, which `code_blocks` gives what it has, the same closure a \
           document takes: it scrolls a long line sideways, folds and copies its code. `highlights` marks ranges \
           of the value's text, wherever the document shows them.",
          self.frame.demo(
            9,
            reading,
            ".read_only(true).code_blocks(..).link_presentation(..)",
            &[
              "RichTextEditor::new(page.clone())",
              "    .read_only(reading)",
              "    // A plain press on a link, or Enter on it.",
              "    .on_link_click(|target| open(target))",
              "    // A middle press, or Ctrl or Shift with a press.",
              "    .on_link_open_aside(|link, press| open_in_a_tab(link.destination(), press.shift))",
              "    .link_presentation(|link| match pages.has(link.destination()) {",
              "        true => MarkdownLinkPresentation::link(),",
              "        false => MarkdownLinkPresentation::link()",
              "            .style(muted.clone())",
              "            .tooltip(\"This page was deleted\")",
              "            .cursor(CursorIcon::Default)",
              "            .pointer_only(),",
              "    })",
              "    // The closure a `Markdown` takes with `MarkdownProps::code_blocks`.",
              "    .code_blocks(|block, code| {",
              "        block.title(\"Bash\").bar_meta(&format!(\"{} lines\", code.lines())).fold(4)",
              "    })",
              "    // What another version changed, in bytes of `page.get().text`.",
              "    .highlights(changed.iter().map(|range| TextHighlight::new(range.clone(), PaletteColor::Highlight)).collect::<Vec<_>>())",
              "    .mount(ctx)",
            ],
          ),
        ),
        Section::new(
          "States",
          "Empty, the box shows its placeholder. Read only, it is on the muted fill and shows its document read: \
           its box is a stop of Tab, a selection goes through it as through any text of the page, and its tools \
           take no input. A judgment is the color of its edge. Disabled, it is dimmed.",
          self.frame.demo(
            2,
            states,
            ".read_only(true)",
            &[
              "RichTextEditor::new(empty.clone()).placeholder(\"Write the release notes\").mount(ctx)",
              "RichTextEditor::new(terms.clone()).read_only(true).mount(ctx)",
              "RichTextEditor::new(terms.clone()).invalid(true).mount(ctx)",
              "RichTextEditor::new(terms.clone()).disabled(true).mount(ctx)",
            ],
          ),
        ),
        Section::new(
          "Empty blocks",
          "A block placeholder is what an empty block says, as a block editor draws it: in the block the caret is \
           in, in that block's type and in the placeholder's color, while the editor has the focus and nothing is \
           selected. It is drawn over the text: the block keeps its height and the caret its place. Told, every \
           empty block says it. An empty document says its own placeholder in its place.",
          self.frame.demo(
            6,
            blocks,
            ".block_placeholder(\"Type / for blocks\")",
            &[
              "RichTextEditor::new(page.clone())",
              "    .block_placeholder(\"Type / for blocks\")",
              "    .mount(ctx)",
              "",
              "RichTextEditor::new(page.clone())",
              "    .block_placeholder(\"Type / for blocks\")",
              "    .block_placeholder_in_every_empty_block(true)",
              "    .mount(ctx)",
            ],
          ),
        ),
        Section::new(
          "Controller",
          "An app works the editor from outside with a controller it keeps: here the editor has no bar, and the \
           page's own buttons run the commands. A button that `focuses` the editor's text leaves the caret in it.",
          self.frame.demo(
            3,
            driven,
            ".controller(&controller)",
            &[
              "// controller: RichTextController, kept by the page",
              "RichTextEditor::new(value.clone())",
              "    .controller(&controller)",
              "    .toolbar(false)",
              "    .mount(ctx)",
              "",
              "Button::new(\"Bold\")",
              "    .focuses(&controller.input().element_ref())",
              "    .on_click(move |_| { controller.toggle_mark(TextMark::Bold); })",
              "Button::new(\"Link to the docs\")",
              "    .on_click(move |_| { controller.insert_link(\"the docs\", \"https://ivanzaida.github.io/lurq/\"); })",
            ],
          ),
        ),
        Section::new(
          "Props",
          "What a rich text editor is given.",
          props_table(&props, &["value"], self.frame.room()),
        ),
      ],
    )
  }
}

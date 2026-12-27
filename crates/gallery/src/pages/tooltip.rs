//! The page of the tooltip: its playground, a toolbar whose buttons have
//! tooltips, the four sides with and without an arrow, a shortcut and a long
//! text, a note, a mono text, a label cut to its room and an icon button's
//! label, one over a frame, one the page hangs itself, and a hint while a
//! label fits.

use std::sync::Arc;

use lurq::{
  app::{component::Component, ctx::Ctx},
  components::{Column, Placement, Row, Text, TextOverflow},
  core::{ElementRef, Signal},
  layout::{Alignment, layout_kind::Justify},
  node::Element,
  ui::{Button, ButtonVariant, Tooltip, icons},
};

use crate::{
  doc::{Frame, Header, Section},
  kit::{FILL, props_table, quiet},
  playground::{Playground, Shown, Spec, divider, field, flag, prop},
};

/// Something on a stage with what it is under it.
fn item(shown: impl Into<Element>, caption: &str) -> Column {
  Column::new()
    .max_width(FILL)
    .spacing(10.0)
    .align_items(Alignment::Center)
    .child(Row::new().max_width(FILL).child(shown))
    .child(quiet(caption, 12.0))
}

/// What is on a stage, side by side, with room around each for its tooltip.
fn items() -> Row {
  Row::new()
    .width(FILL)
    .padding_vertical(48.0)
    .spacing(72.0)
    .wrap()
    .justify(Justify::Center)
    .align_items(Alignment::End)
}

/// The placements the playground offers: the four sides first, which the page shows too.
const PLACEMENTS: [(&str, Placement); 6] = [
  ("Top", Placement::Top),
  ("Bottom", Placement::Bottom),
  ("Left", Placement::Left),
  ("Right", Placement::Right),
  ("TopStart", Placement::TopStart),
  ("BottomStart", Placement::BottomStart),
];

/// A button of a toolbar: its icon alone.
fn tool(label: &str, icon: &str) -> Button {
  Button::new(label)
    .variant(ButtonVariant::Ghost)
    .icon(icon)
    .icon_only(true)
}

pub struct TooltipPage {
  frame: Frame,
  playground: Playground,
  text: Signal<String>,
  shortcut: Signal<String>,
  /// The placement, as its index in [`PLACEMENTS`].
  placement: Signal<usize>,
  arrow: Signal<bool>,
  force_open: Signal<bool>,
  disabled: Signal<bool>,
  /// The label cut to its room, whose tooltip shows only while it is cut.
  cut: ElementRef,
  /// The box a chip sits in, whose tooltip keeps clear of it.
  chip_box: ElementRef,
  /// The button whose tooltip the page hangs, and whether the pointer is on it.
  hung: ElementRef,
  pointed: Signal<bool>,
  /// A short label whose tooltip says a hint while it fits.
  hinted: ElementRef,
}

impl TooltipPage {
  /// The playground: a button with the tooltip the panel's props make.
  fn play(&self, ctx: &mut Ctx) -> Element {
    let (text, shortcut, chosen) = (self.text.get(), self.shortcut.get(), self.placement.get());
    let (placement_name, placement) = PLACEMENTS[chosen.min(PLACEMENTS.len() - 1)];
    let (arrow, open, disabled) = (self.arrow.get(), self.force_open.get(), self.disabled.get());
    let plain = {
      let (text, shortcut) = (text.clone(), shortcut.clone());
      move || {
        Tooltip::new(&text)
          .shortcut(&shortcut)
          .placement(placement)
          .arrow(arrow)
          .disabled(disabled)
      }
    };
    let (record, words) = (self.playground.recorder(), text.clone());
    let button = Button::new("Copy")
      .variant(ButtonVariant::Outline)
      .icon("copy")
      .on_click(move |_| record(format!("pressed: {words:?} went")));
    let shown = self
      .playground
      .styled(plain())
      .force_open(open.then_some(true))
      .mount(ctx, button);

    let mut code = vec![format!("Tooltip::new({text:?})")];
    if !shortcut.is_empty() {
      code.push(format!("    .shortcut({shortcut:?})"));
    }
    if placement != Placement::Top {
      code.push(format!("    .placement(Placement::{placement_name})"));
    }
    if arrow {
      code.push("    .arrow(true)".to_owned());
    }
    if open {
      code.push("    .force_open(Some(true))".to_owned());
    }
    if disabled {
      code.push("    .disabled(true)".to_owned());
    }
    code.push("    .mount(ctx, Button::new(\"Copy\").icon(\"copy\"))".to_owned());

    let mut tree = vec![
      "button    the element it describes, its root the anchor".to_owned(),
      format!("└─ root   6 from the button, {}", placement_name.to_lowercase()),
      format!(
        "   {} panel  primary, radius 6, 10 × 6 padding, at most 200 wide",
        if arrow { "├─" } else { "└─" }
      ),
      format!(
        "   {}  {} label   12, primary foreground",
        if arrow { "│" } else { " " },
        if shortcut.is_empty() { "└─" } else { "├─" }
      ),
    ];
    if !shortcut.is_empty() {
      tree.push(format!(
        "   {}  └─ shortcut  16 high, mono 10   {shortcut:?}",
        if arrow { "│" } else { " " }
      ));
    }
    if arrow {
      tree.push("   └─ arrow    12 × 6, the box's color".to_owned());
    }

    let (to_text, to_shortcut, to_placement) = (self.text.clone(), self.shortcut.clone(), self.placement.clone());
    let (to_arrow, to_open, to_disabled) = (self.arrow.clone(), self.force_open.clone(), self.disabled.clone());
    let set_placement = self.placement.clone();
    let choices: Vec<(&str, usize)> = PLACEMENTS
      .iter()
      .enumerate()
      .map(|(index, (name, _))| (*name, index))
      .collect();
    self.playground.card(
      ctx,
      Spec {
        title: "Tooltip",
        make: Arc::new(move || plain().into()),
        shown: Shown::of(shown),
        fill: false,
        forceable: false,
        facts: if open {
          "open".to_owned()
        } else {
          "on hover and focus".to_owned()
        },
        event: "on_click",
        code,
        tree,
        controls: vec![
          prop("text", "&str", field("text", &self.text)),
          prop("shortcut", "&str", field("shortcut", &self.shortcut)),
          prop(
            "placement",
            "Placement",
            self
              .playground
              .select(0, &choices, &chosen, move |index| set_placement.set(index)),
          ),
          divider(),
          flag("arrow", &self.arrow),
          flag("force open", &self.force_open),
          flag("disabled", &self.disabled),
        ],
        changed: [
          !shortcut.is_empty(),
          placement != Placement::Top,
          arrow,
          !open,
          disabled,
        ]
        .into_iter()
        .filter(|changed| *changed)
        .count(),
        reset: Arc::new(move || {
          to_text.set("Copy link".to_owned());
          to_shortcut.set(String::new());
          to_placement.set(0);
          to_arrow.set(false);
          to_open.set(true);
          to_disabled.set(false);
        }),
      },
    )
  }
}

impl Component for TooltipPage {
  type Props = ();

  fn create(ctx: &mut Ctx) -> Self {
    Self {
      frame: Frame::new(ctx),
      playground: Playground::new(ctx, 1),
      text: ctx.signal("Copy link".to_owned()),
      shortcut: ctx.signal(String::new()),
      placement: ctx.signal(0),
      arrow: ctx.signal(false),
      force_open: ctx.signal(true),
      disabled: ctx.signal(false),
      cut: ctx.element_ref(),
      chip_box: ctx.element_ref(),
      hung: ctx.element_ref(),
      pointed: ctx.signal(false),
      hinted: ctx.element_ref(),
    }
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let mut toolbar = Row::new().spacing(4.0).align_items(Alignment::Center);
    for (label, icon, keys) in [
      ("Cut", "cut", "Ctrl+X"),
      ("Copy", "copy", "Ctrl+C"),
      ("Paste", "paste", "Ctrl+V"),
      ("Bold", "bold", "Ctrl+B"),
      ("Italic", "italic", "Ctrl+I"),
    ] {
      toolbar = toolbar.child(Tooltip::new(label).shortcut(keys).mount(ctx, tool(label, icon)));
    }
    let toolbar = Row::new()
      .width(FILL)
      .padding_vertical(40.0)
      .justify(Justify::Center)
      .child(toolbar);

    let mut sides = items();
    for (name, placement) in &PLACEMENTS[..4] {
      let button = Button::new(name).variant(ButtonVariant::Outline);
      let tooltip = Tooltip::new("Zoom in")
        .placement(*placement)
        .arrow(true)
        .force_open(Some(true));
      sides = sides.child(item(tooltip.mount(ctx, button), &name.to_lowercase()));
    }
    let plain = Tooltip::new("Zoom in").force_open(Some(true));
    sides = sides.child(item(
      plain.mount(ctx, Button::new("Plain").variant(ButtonVariant::Outline)),
      "no arrow",
    ));

    let long = "Blur radius is in logical pixels and scales with the display.";
    let more = items()
      .child(item(
        Tooltip::new("Toggle sidebar")
          .shortcut("Ctrl+B")
          .arrow(true)
          .force_open(Some(true))
          .mount(ctx, tool("Toggle sidebar", "panel-left")),
        "with a shortcut",
      ))
      .child(item(
        Tooltip::new(long)
          .force_open(Some(true))
          .mount(ctx, Button::new("Blur").variant(ButtonVariant::Outline)),
        "a long text wraps at 200",
      ))
      .child(item(
        Tooltip::new("Nothing to export yet").mount(
          ctx,
          Button::new("Export").variant(ButtonVariant::Outline).disabled(true),
        ),
        "a disabled button: hover it",
      ));

    let path = "~/projects/lurq/crates/lurq/src/ui/tooltip.rs";
    let label = Text::new(path)
      .nowrap()
      .text_overflow(TextOverflow::Elipsis)
      .ref_element(self.cut.clone());
    let kinds = items()
      .child(item(
        Tooltip::new("Switch account")
          .note("Signed in as ada@example.com")
          .force_open(Some(true))
          .mount(ctx, Button::new("Account").variant(ButtonVariant::Outline)),
        "a note under its title",
      ))
      .child(item(
        Tooltip::new("cargo test -p lurq --test ui_tests")
          .mono(true)
          .max_width(400.0)
          .force_open(Some(true))
          .mount(ctx, Button::new("Run").variant(ButtonVariant::Outline)),
        "mono, wrapping at 400",
      ))
      .child(item(
        Row::new().width(140.0).child(
          Tooltip::new(path)
            .mono(true)
            .max_width(400.0)
            .when_cut(&self.cut)
            .mount(ctx, label),
        ),
        "a cut label: hover it",
      ))
      .child(item(
        Button::new("Settings")
          .variant(ButtonVariant::Ghost)
          .icon(icons::SETTINGS)
          .icon_only(true)
          .mount(ctx),
        "an icon button's label: hover it",
      ));

    // A chip in a box: its tooltip stands over the box, not over the chip.
    let chip = Tooltip::new("Reaches the agent with the brief")
      .placement(Placement::TopStart)
      .over(&self.chip_box)
      .force_open(Some(true))
      .mount(ctx, Button::new("release-notes").variant(ButtonVariant::Outline));
    let boxed = Row::new()
      .ref_element(self.chip_box.clone())
      .padding(16.0)
      .background(lurq::app::theme::PaletteColor::Muted)
      .child(chip);
    // A button whose tooltip the page shows itself, the moment the pointer comes.
    let (enter, leave) = (self.pointed.clone(), self.pointed.clone());
    let hung = Row::new()
      .ref_element(self.hung.clone())
      .on_mouse_enter(move || enter.set(true))
      .on_mouse_leave(move || leave.set(false))
      .child(tool("Copy", "copy"))
      .child(
        Tooltip::new("Copy")
          .placement(Placement::Bottom)
          .hang(&self.hung, self.pointed.clone()),
      );
    // A short label: while it fits its tooltip says the hint.
    let short = Text::new("ui")
      .nowrap()
      .text_overflow(TextOverflow::Elipsis)
      .ref_element(self.hinted.clone());
    let hinted = Row::new().width(140.0).child(
      Tooltip::new("crates/lurq/src/ui")
        .when_cut(&self.hinted)
        .hint("The design system's components")
        .mount(ctx, short),
    );
    let placed = items()
      .child(item(Column::new().padding_top(48.0).child(boxed), "over the box"))
      .child(item(hung, "hung by the page: hover it"))
      .child(item(hinted, "a hint while it fits: hover it"));

    let rows = [
      (
        "text",
        "&str",
        "",
        "What it says. It is what tooling is told the element is described by, and what the element is called if \
         nothing else names it.",
      ),
      (
        "mount",
        "(ctx, impl Into<Element>)",
        "",
        "Puts the tooltip on the element it describes and returns that element. The pointer and the focus are \
         its root's.",
      ),
      (
        "shortcut",
        "&str",
        "",
        "The keys of a shortcut, after the text in a chip of their own.",
      ),
      (
        "note",
        "&str",
        "",
        "A second line under the text; the text is then its title, in a medium weight.",
      ),
      (
        "mono",
        "bool",
        "false",
        "Its text is a path, a command or code: in the mono family.",
      ),
      (
        "max_width",
        "impl Into<Length>",
        "200",
        "The widest the box is before its text wraps.",
      ),
      (
        "when_cut",
        "&ElementRef",
        "",
        "It shows only while the text whose ref this is is cut by the layout: a label that says itself whole.",
      ),
      (
        "hint",
        "&str",
        "",
        "With when_cut, what it says while the text is whole, in place of nothing.",
      ),
      (
        "over",
        "&ElementRef",
        "",
        "Keeps clear of that element, one around its own, on the side it opens on.",
      ),
      (
        "hang",
        "(&ElementRef, impl Into<OpenState>)",
        "",
        "Not mounted: shown beside the anchor while open is, by the app alone. It takes no pointer.",
      ),
      (
        "placement",
        "Placement",
        "Top",
        "The side of the element it is on and the edge it lines up with, where there is room; on the other side \
         where there is not.",
      ),
      (
        "offset",
        "impl Into<SpacingValue>",
        "6",
        "How far it stands from the element, in place of what the theme gives it.",
      ),
      (
        "collision",
        "CollisionStrategy",
        "FlipThenClamp",
        "What it does where there is no room on its side: to the other side, then moved into the window.",
      ),
      (
        "arrow",
        "bool",
        "false",
        "A triangle from the box to the element, turned with the side it is on.",
      ),
      (
        "open_delay",
        "impl Into<TransitionDuration>",
        "500 ms",
        "How long the pointer rests before it shows. None within 300 ms of another tooltip going, and none for \
         the keyboard's focus.",
      ),
      (
        "close_delay",
        "impl Into<TransitionDuration>",
        "100 ms",
        "How long it stays after the pointer left the element and the tooltip: time to cross between them.",
      ),
      (
        "force_open",
        "Option<bool>",
        "None",
        "Shown whatever the pointer and the focus do, or never: for a gallery, a test, a tour.",
      ),
      ("disabled", "bool", "false", "It never shows."),
    ];
    let playground = self.play(ctx);
    self.frame.page(
      ctx,
      Header {
        breadcrumb: &["Components", "Surfaces & overlays", "Tooltip"],
        title: "Tooltip",
        description: "A short text beside an element while the pointer rests on it or the keyboard's focus is on \
                      it: what an icon button does, and the keys that do it too.",
        import: Some("use lurq::{components::Placement, ui::Tooltip};"),
        status: Some("Stable"),
        since: Some("0.62"),
        source: file!(),
      },
      vec![
        Section::new(
          "Playground",
          "Every prop of Tooltip is a control on the right. With force open on, the tooltip stays; turn it off and \
           rest the pointer on the button, or reach it with Tab. A press of the button puts the tooltip away.",
          playground,
        ),
        Section::new(
          "On a toolbar",
          "Rest the pointer on a button: its tooltip shows after half a second, and the next one along shows at \
           once. The pointer can be moved onto a tooltip to read it. Tab shows them with no delay, and Escape puts \
           one away.",
          self.frame.demo(
            0,
            toolbar,
            "Tooltip::new(\"Copy\").shortcut(\"Ctrl+C\").mount(ctx, button)",
            &[
              "let copy = Button::new(\"Copy\")",
              "    .variant(ButtonVariant::Ghost)",
              "    .icon(\"copy\")",
              "    .icon_only(true);",
              "Tooltip::new(\"Copy\").shortcut(\"Ctrl+C\").mount(ctx, copy)",
            ],
          ),
        ),
        Section::new(
          "Sides",
          "Above the element unless it says otherwise, 6 from it and centered on it. The arrow points at the \
           element, and turns with the tooltip where there is no room on its side.",
          self.frame.demo(
            1,
            sides,
            ".placement(Placement::Bottom).arrow(true)",
            &[
              "let zoom = Button::new(\"Bottom\").variant(ButtonVariant::Outline);",
              "Tooltip::new(\"Zoom in\")",
              "    .placement(Placement::Bottom)",
              "    .arrow(true)",
              "    .mount(ctx, zoom)",
            ],
          ),
        ),
        Section::new(
          "A shortcut, a longer text, a disabled button",
          "A shortcut is a chip after the text. A text longer than 200 wraps, with 8 above and below it. A disabled \
           button shows its tooltip too: it can say why it is disabled.",
          self.frame.demo(
            2,
            more,
            ".shortcut(\"Ctrl+B\")",
            &[
              "Tooltip::new(\"Toggle sidebar\")",
              "    .shortcut(\"Ctrl+B\")",
              "    .arrow(true)",
              "    .mount(ctx, sidebar_button)",
              "",
              "Tooltip::new(\"Blur radius is in logical pixels and scales with the display.\")",
              "    .mount(ctx, blur_button)",
              "",
              "let export = Button::new(\"Export\").variant(ButtonVariant::Outline).disabled(true);",
              "Tooltip::new(\"Nothing to export yet\").mount(ctx, export)",
            ],
          ),
        ),
        Section::new(
          "A note, a mono text, a cut label, an icon button",
          "A note is a second line under the title. A path or a command is in the mono family, and may wrap wider \
           than 200. A label cut to its room says itself whole in a tooltip only while it is cut. An icon-only \
           button mounted outside a toolbar has its label as its tooltip.",
          self.frame.demo(
            3,
            kinds,
            ".note(..) .mono(true) .when_cut(&label)",
            &[
              "Tooltip::new(\"Switch account\").note(\"Signed in as ada@example.com\").mount(ctx, account)",
              "",
              "Tooltip::new(command).mono(true).max_width(400.0).mount(ctx, run)",
              "",
              "let words = Text::new(path).nowrap().text_overflow(TextOverflow::Elipsis).ref_element(label.clone());",
              "Tooltip::new(path).mono(true).when_cut(&label).mount(ctx, words)",
              "",
              "Button::new(\"Settings\").icon(icons::SETTINGS).icon_only(true).mount(ctx)",
            ],
          ),
        ),
        Section::new(
          "Over a frame, hung by the app, a hint",
          "A chip's tooltip keeps clear of the box the chip sits in. A toolbar may show its tooltips itself: the page \
           hangs this one beside its button and shows it while the pointer is on the button. A label that fits says \
           a hint of its own.",
          self.frame.demo(
            4,
            placed,
            ".over(&frame) .hang(&anchor, shown) .hint(..)",
            &[
              "Tooltip::new(\"Reaches the agent\").placement(Placement::TopStart).over(&frame).mount(ctx, chip)",
              "",
              "// among the button's row's children; pointed: Signal<bool> the row sets",
              "Tooltip::new(\"Copy\").placement(Placement::Bottom).hang(&anchor, pointed.clone())",
              "",
              "Tooltip::new(path).when_cut(&label).hint(\"The design system's components\").mount(ctx, words)",
            ],
          ),
        ),
        Section::new(
          "Props",
          "What a tooltip is given.",
          props_table(&rows, &["text", "mount"], self.frame.room()),
        ),
      ],
    )
  }
}

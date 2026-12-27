//! The page of the switch: its playground, the switch bound to a signal, its
//! states, the track alone in a row of settings, and a switch pressed as a whole in a row pressed of its own.

use std::sync::Arc;

use lurq::{
  app::{
    component::Component,
    ctx::Ctx,
    theme::{PaletteColor, RadiusSize},
  },
  components::{Column, Row},
  core::Signal,
  layout::{Alignment, layout_kind::Justify, text_style::FontWeight},
  node::Element,
  ui::{Interaction, Switch},
};

use crate::{
  doc::{Frame, Header, Section},
  kit::{FILL, line, props_table, quiet, text},
  playground::{Playground, Shown, Spec, divider, field, flag, prop},
};

/// Something on a stage with what it is under it.
fn item(shown: impl Into<Element>, caption: &str) -> Column {
  Column::new()
    .max_width(FILL)
    .spacing(9.0)
    .child(Row::new().max_width(FILL).child(shown))
    .child(quiet(caption, 12.0))
}

/// What is on a stage, side by side; what does not fit goes on to the next line.
fn items() -> Row {
  Row::new().width(FILL).spacing(28.0).wrap().align_items(Alignment::End)
}

pub struct SwitchPage {
  frame: Frame,
  playground: Playground,
  label: Signal<String>,
  on: Signal<bool>,
  label_hidden: Signal<bool>,
  whole: Signal<bool>,
  invalid: Signal<bool>,
  disabled: Signal<bool>,
  dark: Signal<bool>,
  motion: Signal<bool>,
  sync: Signal<bool>,
  paused: Signal<bool>,
  /// The switch pressed as a whole in a row of its own, and how many times the row was pressed.
  enforced: Signal<bool>,
  row_presses: Signal<usize>,
  /// Whether the switch with a long label is on.
  long_label: Signal<bool>,
}

impl SwitchPage {
  /// The playground: the switch as the panel's props make it.
  fn play(&self, ctx: &mut Ctx) -> Element {
    let (label, on) = (self.label.get(), self.on.get());
    let (label_hidden, invalid, disabled) = (self.label_hidden.get(), self.invalid.get(), self.disabled.get());
    let whole = self.whole.get();
    let (record, set) = (self.playground.recorder(), self.on.clone());
    let plain = {
      let label = label.clone();
      move || {
        Switch::new(&label)
          .on(on)
          .label_hidden(label_hidden)
          .whole(whole)
          .invalid(invalid)
          .disabled(disabled)
      }
    };
    let switch = plain()
      .force(self.playground.forced())
      .bind(set)
      .on_change(move |next| record(format!("on_change({next})")));

    let mut code = vec![format!("Switch::new({label:?})")];
    if label_hidden {
      code.push("    .label_hidden(true)".to_owned());
    }
    if whole {
      code.push("    .whole(true)".to_owned());
    }
    if invalid {
      code.push("    .invalid(true)".to_owned());
    }
    if disabled {
      code.push("    .disabled(true)".to_owned());
    }
    code.push("    .bind(dark)".to_owned());

    let mut tree = vec![
      format!("root      {}", self.playground.measured()),
      format!(
        "{} track     36 × 20 px   {}",
        if label_hidden { "└─" } else { "├─" },
        if on { "on" } else { "off" }
      ),
      format!(
        "{}  └─ thumb  16 × 16 px   at the {}",
        if label_hidden { " " } else { "│" },
        if on { "end" } else { "start" }
      ),
    ];
    if !label_hidden {
      tree.push(format!("└─ label     {label:?}"));
    }

    let to_label = self.label.clone();
    let flags = [
      self.on.clone(),
      self.label_hidden.clone(),
      self.whole.clone(),
      self.invalid.clone(),
      self.disabled.clone(),
    ];
    self.playground.card(
      ctx,
      Spec {
        title: "Switch",
        make: Arc::new(move || plain().into()),
        shown: Shown::of(self.playground.styled(switch)),
        fill: false,
        forceable: true,
        facts: if on { "on".to_owned() } else { "off".to_owned() },
        event: "on_change",
        code,
        tree,
        controls: vec![
          prop("label", "&str", field("label", &self.label)),
          divider(),
          flag("on", &self.on),
          flag("label_hidden", &self.label_hidden),
          flag("whole", &self.whole),
          flag("invalid", &self.invalid),
          flag("disabled", &self.disabled),
        ],
        changed: [on, label_hidden, whole, invalid, disabled]
          .into_iter()
          .filter(|changed| *changed)
          .count(),
        reset: Arc::new(move || {
          to_label.set("Dark mode".to_owned());
          for flag in &flags {
            flag.set(false);
          }
        }),
      },
    )
  }

  /// A row of settings: what the setting is and what it does on the left, its switch at the end.
  fn setting(title: &str, about: &str, on: &Signal<bool>) -> Row {
    let set = on.clone();
    Row::new()
      .width(FILL)
      .padding_horizontal(16.0)
      .padding_vertical(12.0)
      .spacing(16.0)
      .align_items(Alignment::Center)
      .justify(Justify::SpaceBetween)
      .child(
        Column::new()
          .flex(1.0)
          .spacing(2.0)
          .child(text(title, 14.0, FontWeight::Medium))
          .child(text(about, 13.0, FontWeight::Normal).color(PaletteColor::MutedForeground)),
      )
      .child(
        Switch::new(title)
          .label_hidden(true)
          .on(on.get())
          .on_change(move |next| set.set(next)),
      )
  }
}

impl Component for SwitchPage {
  type Props = ();

  fn create(ctx: &mut Ctx) -> Self {
    Self {
      frame: Frame::new(ctx),
      playground: Playground::new(ctx, 0),
      label: ctx.signal("Dark mode".to_owned()),
      on: ctx.signal(false),
      label_hidden: ctx.signal(false),
      whole: ctx.signal(false),
      invalid: ctx.signal(false),
      disabled: ctx.signal(false),
      dark: ctx.signal(true),
      motion: ctx.signal(false),
      sync: ctx.signal(true),
      paused: ctx.signal(false),
      enforced: ctx.signal(true),
      row_presses: ctx.signal(0),
      long_label: ctx.signal(true),
    }
  }

  fn render(&self, ctx: &mut Ctx) -> impl Into<Element> {
    let bound = |label: &str, on: &Signal<bool>| Switch::new(label).bind(on.clone());
    let says = |on: &Signal<bool>| {
      if on.get() {
        "the signal has: true"
      } else {
        "the signal has: false"
      }
    };
    let live = items()
      .child(item(bound("Dark mode", &self.dark), says(&self.dark)))
      .child(item(bound("Reduce motion", &self.motion), says(&self.motion)));
    let states = items()
      .child(item(Switch::new("Off"), "off"))
      .child(item(Switch::new("On").on(true), "on"))
      .child(item(
        Switch::new("Focused").force(Some(Interaction::FocusVisible)),
        "focus-visible",
      ))
      .child(item(Switch::new("Invalid").invalid(true), "invalid"))
      .child(item(Switch::new("Disabled").disabled(true), "disabled"))
      .child(item(
        Switch::new("Disabled, on").on(true).disabled(true),
        "disabled, on",
      ));
    let settings = Column::new()
      .width(FILL)
      .clip()
      .rounded(RadiusSize::Md)
      .background(PaletteColor::Background)
      .border(line())
      .child(Self::setting(
        "Sync in background",
        "Keep this device up to date while the app is closed.",
        &self.sync,
      ))
      .child(
        Self::setting(
          "Pause notifications",
          "Nothing is shown until this is turned off again.",
          &self.paused,
        )
        .border_top(line()),
      );
    let long_label = Column::new().width(280.0).max_width(FILL).child(
      Switch::new("Pause every agent of the project while the computer runs on its battery")
        .label_wraps(true)
        .whole(true)
        .bind(self.long_label.clone()),
    );
    let (enforced, presses) = (self.enforced.clone(), self.row_presses.clone());
    let whole = Column::new()
      .width(FILL)
      .spacing(9.0)
      .child(
        Row::new()
          .width(FILL)
          .padding_horizontal(16.0)
          .padding_vertical(12.0)
          .spacing(16.0)
          .align_items(Alignment::Center)
          .justify(Justify::SpaceBetween)
          .rounded(RadiusSize::Md)
          .background(PaletteColor::Background)
          .border(line())
          .on_click(move |_| presses.update(|count| *count += 1))
          .child(text("Rule: no force-push", 14.0, FontWeight::Medium))
          .child(
            Switch::new("Enforced")
              .whole(true)
              .id("enforced")
              .on(enforced.get())
              .on_change(move |next| enforced.set(next)),
          ),
      )
      .child(quiet(
        &format!(
          "the row was pressed {} times; a press of the switch is the switch's alone",
          self.row_presses.get()
        ),
        12.0,
      ));
    let rows = [
      (
        "label",
        "&str",
        "",
        "The text beside the track, and what the switch is called. A press of it is a press of the switch.",
      ),
      (
        "on",
        "bool",
        "false",
        "Whether it is on. The switch does not keep it: the app says so.",
      ),
      (
        "bind",
        "Signal<bool>",
        "",
        "In place of on and a handler: on while the signal is true, which a press turns.",
      ),
      (
        "on_change",
        "impl Fn(bool)",
        "",
        "Called on a press with what the switch is to be: on if it was off. Bound, after the signal is set; not \
         when the app sets it.",
      ),
      (
        "invalid",
        "bool",
        "false",
        "What it holds is wrong, where a field says so: the track is edged in the destructive color.",
      ),
      (
        "label_hidden",
        "bool",
        "false",
        "The track alone, where the text is somewhere else. The label is still what the switch is called.",
      ),
      (
        "label_wraps",
        "bool",
        "false",
        "The label goes on to more lines within the width the switch is given, the track beside its first line.",
      ),
      (
        "whole",
        "bool",
        "false",
        "The track and the label are one control: pressed, focused and ringed as a whole, the id on the whole \
         and the parts named after it (x-track, x-thumb, x-label).",
      ),
      (
        "element_ref",
        "ElementRef",
        "",
        "Refers to what is pressed and focused: the track, or the whole. What the app moves the focus to \
         (ctx.focus(&element)), or a popup hangs from.",
      ),
      (
        "disabled",
        "bool",
        "false",
        "Half the opacity, with its label; it takes no input.",
      ),
      (
        "focusable",
        "bool",
        "true",
        "False: nothing of it takes the focus, by a press, Tab, the arrows or a request, and a press still \
         does what it did and leaves the focus where it was.",
      ),
    ];
    let playground = self.play(ctx);
    self.frame.page(
      ctx,
      Header {
        breadcrumb: &["Components", "Inputs", "Switch"],
        title: "Switch",
        description: "A setting that is on or off and takes effect at once: dark mode, sync in the background, \
                      notifications paused.",
        import: Some("use lurq::ui::Switch;"),
        status: Some("Stable"),
        since: Some("0.62"),
        source: file!(),
      },
      vec![
        Section::new(
          "Playground",
          "Every prop of Switch is a control on the right. The switch on the stage is live: a press of its track or \
           of its label turns it, and the thumb slides to the other end.",
          playground,
        ),
        Section::new(
          "Switch",
          "The page holds whether each is on, in a signal the switch is bound to. Tab reaches the track, and Space \
           or Enter presses it.",
          self.frame.demo(
            0,
            live,
            "Switch::new(\"Dark mode\").bind(dark)",
            &[
              "// dark, motion: Signal<bool>",
              "Switch::new(\"Dark mode\").bind(dark)",
              "Switch::new(\"Reduce motion\").bind(motion)",
              "",
              "// The same, with the app's own handler:",
              "let set = motion.clone();",
              "Switch::new(\"Reduce motion\")",
              "    .on(motion.get())",
              "    .on_change(move |on| set.set(on))",
            ],
          ),
        ),
        Section::new(
          "States",
          "Off the track is the color of an input's edge, on it is the primary color. The ring of the focus is the \
           track's, an invalid switch has its track edged in the destructive color, and a disabled switch is dimmed \
           with its label.",
          self.frame.demo(
            1,
            states,
            ".on(true)",
            &[
              "Switch::new(\"Off\")",
              "Switch::new(\"On\").on(true)",
              "",
              "// Drawn focused from the keyboard with nothing focused: for a gallery, a test.",
              "Switch::new(\"Focused\").force(Some(Interaction::FocusVisible))",
              "",
              "Switch::new(\"Invalid\").invalid(true)",
              "Switch::new(\"Disabled\").disabled(true)",
              "Switch::new(\"Disabled, on\").on(true).disabled(true)",
            ],
          ),
        ),
        Section::new(
          "In a row of settings",
          "The track alone at the end of a row that says what the setting is. The switch is still called by its \
           label, which tooling that reads the tree is told.",
          self.frame.demo(
            2,
            settings,
            ".label_hidden(true)",
            &[
              "// sync: Signal<bool>",
              "let set = sync.clone();",
              "Row::new()",
              "    .width(Dimension::Pct(100.0))",
              "    .align_items(Alignment::Center)",
              "    .justify(Justify::SpaceBetween)",
              "    .child(",
              "        Column::new()",
              "            .child(Text::new(\"Sync in background\"))",
              "            .child(Text::new(\"Keep this device up to date while the app is closed.\")),",
              "    )",
              "    .child(",
              "        Switch::new(\"Sync in background\")",
              "            .label_hidden(true)",
              "            .on(sync.get())",
              "            .on_change(move |on| set.set(on)),",
              "    )",
            ],
          ),
        ),
        Section::new(
          "Pressed as a whole, in a row pressed of its own",
          "With whole(true) the track and the label are one control, one ring around both, and the id is on the \
           whole. A press of a switch, whole or not, is its own: the row around it, which counts its presses, is \
           not pressed by it.",
          self.frame.demo(
            3,
            whole,
            ".whole(true)",
            &[
              "Row::new()",
              "    .on_click(move |_| open_rule())",
              "    .child(Text::new(\"Rule: no force-push\"))",
              "    .child(",
              "        Switch::new(\"Enforced\")",
              "            .whole(true)",
              "            .id(\"enforced\") // enforced-track, enforced-thumb, enforced-label",
              "            .bind(enforced),",
              "    )",
            ],
          ),
        ),
        Section::new(
          "A label over several lines",
          "With label_wraps(true) a long label goes on to more lines within the width the switch is given, the \
           track beside its first line.",
          self.frame.demo(
            4,
            long_label,
            ".label_wraps(true)",
            &["Switch::new(\"Pause every agent of the project while …\").label_wraps(true).whole(true).bind(pause)"],
          ),
        ),
        Section::new(
          "Props",
          "What a switch is given.",
          props_table(&rows, &["label"], self.frame.room()),
        ),
      ],
    )
  }
}

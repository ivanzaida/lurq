//! What an element says of itself to assistive tools: its role, name and state.

use std::sync::Arc;

use super::Role;

/// Whether a check box, a switch or a toggle button is on: ARIA's `true`, `false` and `mixed`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Toggled {
  False,
  True,
  /// Some of what it stands for is on: a check box over a list where some are checked.
  Mixed,
}

impl From<bool> for Toggled {
  fn from(on: bool) -> Self {
    if on { Toggled::True } else { Toggled::False }
  }
}

/// The kind of popup an element opens (ARIA's `aria-haspopup`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HasPopup {
  /// A menu: what ARIA's `true` means.
  Menu,
  ListBox,
  Tree,
  Grid,
  Dialog,
}

/// Which of a set is the current one (ARIA's `aria-current`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Current {
  /// The current one of the set, of no kind more particular (ARIA's `true`).
  Item,
  Page,
  Step,
  Location,
  Date,
  Time,
}

/// How a change of what a region says is announced (ARIA's `aria-live`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Live {
  Off,
  /// Once what is being said is done.
  Polite,
  /// At once.
  Assertive,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Orientation {
  Horizontal,
  Vertical,
}

/// How a column's rows are sorted by it (ARIA's `aria-sort`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sort {
  Ascending,
  Descending,
  Other,
}

/// What a text box offers while it is typed in (ARIA's `aria-autocomplete`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AutoComplete {
  Inline,
  List,
  Both,
}

/// What an element says of itself to assistive tools: its [`Role`], name and description, its state and value,
/// where it is in a set, and what it controls. Each is said or not: what is not said is worked out from the element
/// where it can be (a button's name from its text, a text box's role from its kind) when the tree is read.
///
/// Built as a component builds its element: `Semantics::new(Role::Button).name("Save").expanded(open)`, given to
/// the element's `.semantics(..)`. What an earlier call said stands; a later one adds what was not said: what the
/// app says of a component comes before what the component says of itself, and stands over it.
///
/// The DevTools and the MCP server show it in ARIA's words (`a11y_role=button`, `a11y_expanded=true`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Semantics {
  pub(crate) role: Option<Role>,
  pub(crate) name: Option<Arc<str>>,
  pub(crate) description: Option<Arc<str>>,
  pub(crate) role_description: Option<Arc<str>>,
  pub(crate) language: Option<Arc<str>>,
  pub(crate) hidden: Option<bool>,
  pub(crate) disabled: Option<bool>,
  pub(crate) disabled_reason: Option<Arc<str>>,
  pub(crate) read_only: Option<bool>,
  pub(crate) required: Option<bool>,
  pub(crate) invalid: Option<bool>,
  pub(crate) busy: Option<bool>,
  pub(crate) modal: Option<bool>,
  pub(crate) multiline: Option<bool>,
  pub(crate) multiselectable: Option<bool>,
  pub(crate) checked: Option<Toggled>,
  pub(crate) pressed: Option<Toggled>,
  pub(crate) expanded: Option<bool>,
  pub(crate) selected: Option<bool>,
  pub(crate) current: Option<Current>,
  pub(crate) has_popup: Option<HasPopup>,
  pub(crate) orientation: Option<Orientation>,
  pub(crate) live: Option<Live>,
  pub(crate) sort: Option<Sort>,
  pub(crate) autocomplete: Option<AutoComplete>,
  pub(crate) value: Option<Arc<str>>,
  pub(crate) value_text: Option<Arc<str>>,
  pub(crate) value_now: Option<f64>,
  pub(crate) value_min: Option<f64>,
  pub(crate) value_max: Option<f64>,
  pub(crate) level: Option<i32>,
  pub(crate) position_in_set: Option<i32>,
  pub(crate) set_size: Option<i32>,
  pub(crate) row_index: Option<i32>,
  pub(crate) row_count: Option<i32>,
  pub(crate) column_index: Option<i32>,
  pub(crate) column_count: Option<i32>,
  pub(crate) controls: Option<Arc<str>>,
  pub(crate) active_descendant: Option<Arc<str>>,
  /// The item the keys are on while the focus stays in what opened its list (a combo box's highlighted option):
  /// what `active_descendant` names, told from another of the same name. lurq's own, not one of ARIA's words.
  pub(crate) active: Option<bool>,
}

/// What is said, read: a state, if one is said.
macro_rules! getters {
  ($($kind:ident $getter:ident: $field:ident $(-> $ty:ty)?;)+) => {
    $(getters!(@one $kind $getter $field $($ty)?);)+
  };
  (@one copied $getter:ident $field:ident $ty:ty) => {
    #[doc = concat!("What is said of `", stringify!($field), "`, if it is.")]
    pub fn $getter(&self) -> Option<$ty> {
      self.$field
    }
  };
  (@one text $getter:ident $field:ident) => {
    #[doc = concat!("What is said of `", stringify!($field), "`, if it is.")]
    pub fn $getter(&self) -> Option<&str> {
      self.$field.as_deref()
    }
  };
}

macro_rules! setters {
  ($($(#[$doc:meta])* $field:ident: $ty:ty => |$v:ident| $conv:expr;)+) => {
    $(
      $(#[$doc])*
      pub fn $field(mut self, $v: $ty) -> Self {
        self.$field = Some($conv);
        self
      }
    )+
  };
}

impl Semantics {
  /// An element that is a `role`.
  pub fn new(role: Role) -> Self {
    Self {
      role: Some(role),
      ..Self::default()
    }
  }

  /// Nothing said yet: an element whose role is worked out from what it is, with what is said after.
  pub fn none() -> Self {
    Self::default()
  }

  setters! {
    /// What the element is.
    role: Role => |role| role;
    /// What the element is called: what a screen reader says for it, and finds it by. Words of the app's locale.
    name: impl Into<Arc<str>> => |name| name.into();
    /// What else is said of it after its name: a field's hint or error, a tooltip's text.
    description: impl Into<Arc<str>> => |text| text.into();
    /// A word for what it is where its role's own does not say it ("slide", "carousel"). Words of the locale.
    role_description: impl Into<Arc<str>> => |text| text.into();
    /// The language its words are in, as a BCP 47 tag (`"uk"`, `"rust"` for code).
    language: impl Into<Arc<str>> => |tag| tag.into();
    /// The element and all it holds are nothing to assistive tools: a decoration, a chart's axis said elsewhere.
    hidden: bool => |hidden| hidden;
    /// It is there, and cannot be used.
    disabled: bool => |disabled| disabled;
    /// Why it cannot be used.
    disabled_reason: impl Into<Arc<str>> => |text| text.into();
    read_only: bool => |read_only| read_only;
    required: bool => |required| required;
    invalid: bool => |invalid| invalid;
    /// What it holds is being loaded or changed, and is not to be read until it is done.
    busy: bool => |busy| busy;
    /// A dialog that keeps the rest of the window from being used while it is open.
    modal: bool => |modal| modal;
    multiline: bool => |multiline| multiline;
    multiselectable: bool => |multiselectable| multiselectable;
    /// A check box's, a radio's or a switch's state: `true`, `false` or [`Toggled::Mixed`].
    checked: impl Into<Toggled> => |checked| checked.into();
    /// A toggle button's state.
    pressed: impl Into<Toggled> => |pressed| pressed.into();
    /// Whether what it opens or shows (a menu, a section, a tree's branch) is open. Not said: it opens nothing.
    expanded: bool => |expanded| expanded;
    /// Whether it is the chosen one of a set: a tab, an option, a row.
    selected: bool => |selected| selected;
    current: Current => |current| current;
    has_popup: HasPopup => |popup| popup;
    orientation: Orientation => |orientation| orientation;
    /// How a change of what it says is announced.
    live: Live => |live| live;
    sort: Sort => |sort| sort;
    autocomplete: AutoComplete => |autocomplete| autocomplete;
    /// Its value, said as a text, where it is no number in a range: a color's, a date's.
    value: impl Into<Arc<str>> => |text| text.into();
    /// How its number is said: "3 of 10", "50%".
    value_text: impl Into<Arc<str>> => |text| text.into();
    value_now: f64 => |now| now;
    value_min: f64 => |min| min;
    value_max: f64 => |max| max;
    /// A heading's level, from 1; a tree item's depth.
    level: i32 => |level| level;
    /// Where it is in its set, from 1.
    position_in_set: i32 => |position| position;
    /// How many its set holds, or -1 where that is not known.
    set_size: i32 => |size| size;
    row_index: i32 => |index| index;
    row_count: i32 => |count| count;
    column_index: i32 => |index| index;
    column_count: i32 => |count| count;
    /// The ids of the elements it controls, separated by spaces: a tab's panel.
    controls: impl Into<Arc<str>> => |ids| ids.into();
    /// The one of what it controls that is active while it keeps the focus: a combo box's option, by its id or by
    /// what it is called. A screen reader says it as the keys move, as if it had the focus.
    active_descendant: impl Into<Arc<str>> => |which| which.into();
  }

  /// Whether the keys are on this item while the focus stays in what opened its list.
  pub(crate) fn active(mut self, active: bool) -> Self {
    self.active = Some(active);
    self
  }

  /// Its number in a range: where it is, and the range's ends.
  pub fn range(self, now: f64, min: f64, max: f64) -> Self {
    self.value_now(now).value_min(min).value_max(max)
  }

  /// The role said, if one is.
  pub fn get_role(&self) -> Option<Role> {
    self.role
  }

  /// The name said, if one is.
  pub fn get_name(&self) -> Option<&str> {
    self.name.as_deref()
  }

  /// The description said, if one is.
  pub fn get_description(&self) -> Option<&str> {
    self.description.as_deref()
  }

  /// Its value said as a text, if one is.
  pub fn get_value(&self) -> Option<&str> {
    self.value.as_deref()
  }

  getters! {
    copied get_hidden: hidden -> bool;
    copied get_disabled: disabled -> bool;
    copied get_read_only: read_only -> bool;
    copied get_required: required -> bool;
    copied get_invalid: invalid -> bool;
    copied get_busy: busy -> bool;
    copied get_modal: modal -> bool;
    copied get_multiline: multiline -> bool;
    copied get_multiselectable: multiselectable -> bool;
    copied get_checked: checked -> Toggled;
    copied get_pressed: pressed -> Toggled;
    copied get_expanded: expanded -> bool;
    copied get_selected: selected -> bool;
    copied get_current: current -> Current;
    copied get_has_popup: has_popup -> HasPopup;
    copied get_orientation: orientation -> Orientation;
    copied get_live: live -> Live;
    copied get_sort: sort -> Sort;
    copied get_autocomplete: autocomplete -> AutoComplete;
    copied get_value_now: value_now -> f64;
    copied get_value_min: value_min -> f64;
    copied get_value_max: value_max -> f64;
    copied get_level: level -> i32;
    copied get_position_in_set: position_in_set -> i32;
    copied get_set_size: set_size -> i32;
    copied get_row_index: row_index -> i32;
    copied get_row_count: row_count -> i32;
    copied get_column_index: column_index -> i32;
    copied get_column_count: column_count -> i32;
    text get_role_description: role_description;
    text get_language: language;
    text get_disabled_reason: disabled_reason;
    text get_value_text: value_text;
    text get_controls: controls;
    text get_active_descendant: active_descendant;
  }

  /// Whether it is said to be hidden from assistive tools.
  pub fn is_hidden(&self) -> bool {
    self.hidden == Some(true)
  }

  /// Nothing said, shared.
  pub(crate) fn empty() -> &'static Semantics {
    static EMPTY: std::sync::LazyLock<Semantics> = std::sync::LazyLock::new(Semantics::default);
    &EMPTY
  }

  /// Whether nothing is said.
  pub fn is_empty(&self) -> bool {
    *self == Self::default()
  }

  /// Takes what `other` says over what this says; what `other` does not say stays.
  pub fn merge(&mut self, other: Semantics) {
    self.combine(other, true);
  }

  /// Takes what `other` says where this says nothing; what this says stays. What an element's builder is given
  /// is put together so: what the app says of a component before the component says it of itself stands.
  pub fn fill(&mut self, other: Semantics) {
    self.combine(other, false);
  }

  fn combine(&mut self, other: Semantics, over: bool) {
    macro_rules! take {
      ($($field:ident),+) => {
        $(if other.$field.is_some() && (over || self.$field.is_none()) { self.$field = other.$field; })+
      };
    }
    take!(
      role,
      name,
      description,
      role_description,
      language,
      hidden,
      disabled,
      disabled_reason,
      read_only,
      required,
      invalid,
      busy,
      modal,
      multiline,
      multiselectable,
      checked,
      pressed,
      expanded,
      selected,
      current,
      has_popup,
      orientation,
      live,
      sort,
      autocomplete,
      value,
      value_text,
      value_now,
      value_min,
      value_max,
      level,
      position_in_set,
      set_size,
      row_index,
      row_count,
      column_index,
      column_count,
      controls,
      active_descendant,
      active
    );
  }
}

/// The attributes, in ARIA's words, that tooling shows: `a11y_role`, `a11y_expanded`, ... Also what
/// `describe("a11y_*", ..)` is read into.
pub(crate) mod words {
  use super::*;

  /// Whether `key` is one of what the semantics are said under, in ARIA's words.
  pub(crate) fn is_semantic(key: &str) -> bool {
    key.starts_with("a11y_") || key == "aria-label" || key == "aria-description"
  }

  fn boolean(value: &str) -> Option<bool> {
    match value {
      "true" => Some(true),
      "false" => Some(false),
      _ => None,
    }
  }

  fn toggled(value: &str) -> Option<Toggled> {
    match value {
      "mixed" => Some(Toggled::Mixed),
      other => boolean(other).map(Toggled::from),
    }
  }

  fn number(value: &str) -> Option<f64> {
    value.trim().parse::<f64>().ok().filter(|n| n.is_finite())
  }

  fn integer(value: &str) -> Option<i32> {
    value.trim().parse::<i32>().ok()
  }

  fn text(value: &Arc<str>) -> Option<Arc<str>> {
    Some(value.clone())
  }

  /// What `value` says under `key` (`"a11y_expanded"`, `"true"`), put into `semantics`. `Some(true)` where it was
  /// taken; `Some(false)` where `key` is one of the semantics' and `value` is not a word of it (it is kept as an
  /// attribute of tooling's, unchanged); `None` where `key` is none of them.
  pub(crate) fn say(semantics: &mut Semantics, key: &str, value: &Arc<str>) -> Option<bool> {
    macro_rules! set {
      ($field:ident, $parsed:expr) => {{
        match $parsed {
          Some(parsed) => {
            semantics.$field = Some(parsed);
            true
          }
          None => false,
        }
      }};
    }
    // ARIA's `false` of a popup and of the current one, and `none` of a sort and of autocomplete, are ARIA's own
    // defaults: nothing is said.
    let taken = match key {
      "a11y_role" => set!(role, Role::from_aria(value)),
      "a11y_name" | "aria-label" => set!(name, text(value)),
      "a11y_description" | "aria-description" => set!(description, text(value)),
      "a11y_roledescription" => set!(role_description, text(value)),
      "a11y_language" => set!(language, text(value)),
      "a11y_hidden" => set!(hidden, boolean(value)),
      "a11y_disabled" => set!(disabled, boolean(value)),
      "a11y_disabled_reason" => set!(disabled_reason, text(value)),
      "a11y_readonly" => set!(read_only, boolean(value)),
      "a11y_required" => set!(required, boolean(value)),
      "a11y_invalid" => set!(invalid, boolean(value)),
      "a11y_busy" => set!(busy, boolean(value)),
      "a11y_modal" => set!(modal, boolean(value)),
      "a11y_multiline" => set!(multiline, boolean(value)),
      "a11y_multiselectable" => set!(multiselectable, boolean(value)),
      "a11y_checked" => set!(checked, toggled(value)),
      "a11y_pressed" => set!(pressed, toggled(value)),
      "a11y_expanded" => set!(expanded, boolean(value)),
      "a11y_selected" => set!(selected, boolean(value)),
      "a11y_current" => match &**value {
        "false" => {
          semantics.current = None;
          true
        }
        "true" => set!(current, Some(Current::Item)),
        "page" => set!(current, Some(Current::Page)),
        "step" => set!(current, Some(Current::Step)),
        "location" => set!(current, Some(Current::Location)),
        "date" => set!(current, Some(Current::Date)),
        "time" => set!(current, Some(Current::Time)),
        _ => false,
      },
      "a11y_haspopup" => match &**value {
        "false" => {
          semantics.has_popup = None;
          true
        }
        "true" | "menu" => set!(has_popup, Some(HasPopup::Menu)),
        "listbox" => set!(has_popup, Some(HasPopup::ListBox)),
        "tree" => set!(has_popup, Some(HasPopup::Tree)),
        "grid" => set!(has_popup, Some(HasPopup::Grid)),
        "dialog" => set!(has_popup, Some(HasPopup::Dialog)),
        _ => false,
      },
      "a11y_orientation" => set!(
        orientation,
        match &**value {
          "horizontal" => Some(Orientation::Horizontal),
          "vertical" => Some(Orientation::Vertical),
          _ => None,
        }
      ),
      "a11y_live" => set!(
        live,
        match &**value {
          "off" => Some(Live::Off),
          "polite" => Some(Live::Polite),
          "assertive" => Some(Live::Assertive),
          _ => None,
        }
      ),
      "a11y_sort" => match &**value {
        "none" => {
          semantics.sort = None;
          true
        }
        "ascending" => set!(sort, Some(Sort::Ascending)),
        "descending" => set!(sort, Some(Sort::Descending)),
        "other" => set!(sort, Some(Sort::Other)),
        _ => false,
      },
      "a11y_autocomplete" => match &**value {
        "none" => {
          semantics.autocomplete = None;
          true
        }
        "inline" => set!(autocomplete, Some(AutoComplete::Inline)),
        "list" => set!(autocomplete, Some(AutoComplete::List)),
        "both" => set!(autocomplete, Some(AutoComplete::Both)),
        _ => false,
      },
      "a11y_value" => set!(value, text(value)),
      "a11y_valuetext" => set!(value_text, text(value)),
      "a11y_valuenow" => set!(value_now, number(value)),
      "a11y_valuemin" => set!(value_min, number(value)),
      "a11y_valuemax" => set!(value_max, number(value)),
      "a11y_level" => set!(level, integer(value)),
      "a11y_posinset" => set!(position_in_set, integer(value)),
      "a11y_setsize" => set!(set_size, integer(value)),
      "a11y_rowindex" => set!(row_index, integer(value)),
      "a11y_rowcount" => set!(row_count, integer(value)),
      "a11y_colindex" => set!(column_index, integer(value)),
      "a11y_colcount" => set!(column_count, integer(value)),
      "a11y_controls" => set!(controls, text(value)),
      "a11y_activedescendant" => set!(active_descendant, text(value)),
      _ => return None,
    };
    Some(taken)
  }

  fn word_of_bool(value: bool) -> Arc<str> {
    Arc::from(if value { "true" } else { "false" })
  }

  fn word_of_toggled(value: Toggled) -> Arc<str> {
    Arc::from(match value {
      Toggled::True => "true",
      Toggled::False => "false",
      Toggled::Mixed => "mixed",
    })
  }

  /// A number as it is said: `120`, not `120.0`.
  pub(crate) fn word_of_number(value: f64) -> Arc<str> {
    if value.fract() == 0.0 && value.abs() < 1e15 {
      Arc::from(format!("{}", value as i64))
    } else {
      Arc::from(format!("{value}"))
    }
  }

  /// What is said, in ARIA's words, in the order of [`Semantics`]' fields.
  pub(crate) fn said(semantics: &Semantics) -> Vec<(Arc<str>, Arc<str>)> {
    let mut words: Vec<(Arc<str>, Arc<str>)> = Vec::new();
    let mut push = |key: &'static str, value: Option<Arc<str>>| {
      if let Some(value) = value {
        words.push((Arc::from(key), value));
      }
    };
    let s = semantics;
    push("a11y_role", s.role.map(|role| Arc::from(role.as_str())));
    push("a11y_name", s.name.clone());
    push("a11y_description", s.description.clone());
    push("a11y_roledescription", s.role_description.clone());
    push("a11y_language", s.language.clone());
    push("a11y_hidden", s.hidden.map(word_of_bool));
    push("a11y_disabled", s.disabled.map(word_of_bool));
    push("a11y_disabled_reason", s.disabled_reason.clone());
    push("a11y_readonly", s.read_only.map(word_of_bool));
    push("a11y_required", s.required.map(word_of_bool));
    push("a11y_invalid", s.invalid.map(word_of_bool));
    push("a11y_busy", s.busy.map(word_of_bool));
    push("a11y_modal", s.modal.map(word_of_bool));
    push("a11y_multiline", s.multiline.map(word_of_bool));
    push("a11y_multiselectable", s.multiselectable.map(word_of_bool));
    push("a11y_checked", s.checked.map(word_of_toggled));
    push("a11y_pressed", s.pressed.map(word_of_toggled));
    push("a11y_expanded", s.expanded.map(word_of_bool));
    push("a11y_selected", s.selected.map(word_of_bool));
    push(
      "a11y_current",
      s.current.map(|current| {
        Arc::from(match current {
          Current::Item => "true",
          Current::Page => "page",
          Current::Step => "step",
          Current::Location => "location",
          Current::Date => "date",
          Current::Time => "time",
        })
      }),
    );
    push(
      "a11y_haspopup",
      s.has_popup.map(|popup| {
        Arc::from(match popup {
          HasPopup::Menu => "menu",
          HasPopup::ListBox => "listbox",
          HasPopup::Tree => "tree",
          HasPopup::Grid => "grid",
          HasPopup::Dialog => "dialog",
        })
      }),
    );
    push(
      "a11y_orientation",
      s.orientation.map(|orientation| {
        Arc::from(match orientation {
          Orientation::Horizontal => "horizontal",
          Orientation::Vertical => "vertical",
        })
      }),
    );
    push(
      "a11y_live",
      s.live.map(|live| {
        Arc::from(match live {
          Live::Off => "off",
          Live::Polite => "polite",
          Live::Assertive => "assertive",
        })
      }),
    );
    push(
      "a11y_sort",
      s.sort.map(|sort| {
        Arc::from(match sort {
          Sort::Ascending => "ascending",
          Sort::Descending => "descending",
          Sort::Other => "other",
        })
      }),
    );
    push(
      "a11y_autocomplete",
      s.autocomplete.map(|autocomplete| {
        Arc::from(match autocomplete {
          AutoComplete::Inline => "inline",
          AutoComplete::List => "list",
          AutoComplete::Both => "both",
        })
      }),
    );
    push("a11y_value", s.value.clone());
    push("a11y_valuetext", s.value_text.clone());
    push("a11y_valuenow", s.value_now.map(word_of_number));
    push("a11y_valuemin", s.value_min.map(word_of_number));
    push("a11y_valuemax", s.value_max.map(word_of_number));
    let integer = |value: Option<i32>| value.map(|value| Arc::from(value.to_string()));
    push("a11y_level", integer(s.level));
    push("a11y_posinset", integer(s.position_in_set));
    push("a11y_setsize", integer(s.set_size));
    push("a11y_rowindex", integer(s.row_index));
    push("a11y_rowcount", integer(s.row_count));
    push("a11y_colindex", integer(s.column_index));
    push("a11y_colcount", integer(s.column_count));
    push("a11y_controls", s.controls.clone());
    push("a11y_activedescendant", s.active_descendant.clone());
    words
  }
}

#[cfg(test)]
mod tests {
  use super::{words::*, *};

  fn said_of(semantics: &Semantics) -> Vec<(String, String)> {
    said(semantics)
      .into_iter()
      .map(|(key, value)| (key.to_string(), value.to_string()))
      .collect()
  }

  #[test]
  fn what_is_said_in_words_reads_back_the_same() {
    let mut semantics = Semantics::default();
    for (key, value) in [
      ("a11y_role", "slider"),
      ("a11y_name", "Volume"),
      ("a11y_valuenow", "120"),
      ("a11y_valuemin", "0"),
      ("a11y_valuemax", "240.5"),
      ("a11y_checked", "mixed"),
      ("a11y_expanded", "false"),
      ("a11y_current", "date"),
      ("a11y_haspopup", "dialog"),
      ("a11y_rowcount", "-1"),
    ] {
      assert_eq!(say(&mut semantics, key, &Arc::from(value)), Some(true), "{key}={value}");
    }
    let words = said_of(&semantics);
    for (key, value) in [
      ("a11y_role", "slider"),
      ("a11y_valuenow", "120"),
      ("a11y_valuemax", "240.5"),
      ("a11y_checked", "mixed"),
      ("a11y_expanded", "false"),
      ("a11y_current", "date"),
      ("a11y_haspopup", "dialog"),
      ("a11y_rowcount", "-1"),
    ] {
      assert!(
        words.contains(&(key.to_owned(), value.to_owned())),
        "{key}={value} in {words:?}"
      );
    }
  }

  #[test]
  fn arias_defaults_are_said_as_nothing() {
    let mut semantics = Semantics::new(Role::Tab)
      .current(Current::Page)
      .has_popup(HasPopup::Menu);
    say(&mut semantics, "a11y_current", &Arc::from("false"));
    say(&mut semantics, "a11y_haspopup", &Arc::from("false"));
    assert_eq!(semantics, Semantics::new(Role::Tab));
  }

  #[test]
  fn a_word_that_is_not_the_semantics_is_not_taken() {
    let mut semantics = Semantics::default();
    assert_eq!(say(&mut semantics, "a11y_role", &Arc::from("save-button")), Some(false));
    assert_eq!(say(&mut semantics, "a11y_expanded", &Arc::from("open")), Some(false));
    assert_eq!(say(&mut semantics, "media_state", &Arc::from("playing")), None);
    assert!(semantics.is_empty());
  }

  #[test]
  fn a_later_call_adds_what_was_not_said() {
    let mut semantics = Semantics::new(Role::Button).name("Save");
    semantics.fill(Semantics::new(Role::MenuItem).name("Store").expanded(true));
    assert_eq!(semantics, Semantics::new(Role::Button).name("Save").expanded(true));
    semantics.merge(Semantics::none().name("Store"));
    assert_eq!(semantics, Semantics::new(Role::Button).name("Store").expanded(true));
  }
}

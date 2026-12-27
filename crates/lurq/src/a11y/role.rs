//! What an element is to assistive tools: its role, in WAI-ARIA's words.

macro_rules! roles {
  ($($(#[$doc:meta])* $variant:ident = $name:literal $(| $alias:literal)*,)+) => {
    /// What an element is to assistive tools (a screen reader, a magnifier, an automation client): a button, a
    /// list, a slider. The roles are WAI-ARIA 1.2's, and [`Role::as_str`] is the word ARIA has for each, which the
    /// DevTools and the MCP server show (`a11y_role=button`); a role is mapped to each system's own where the tree
    /// reaches it.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    #[non_exhaustive]
    pub enum Role {
      $($(#[$doc])* $variant,)+
    }

    impl Role {
      /// Every role, in the order they are declared.
      pub const ALL: &'static [Role] = &[$(Role::$variant,)+];

      #[cfg(feature = "dynamic")]
      pub(crate) const WORDS: &'static [(&'static str, Role)] = &[$(($name, Role::$variant),)+];

      /// The role's word in WAI-ARIA (`"button"`, `"listbox"`, `"img"`).
      pub fn as_str(self) -> &'static str {
        match self {
          $(Role::$variant => $name,)+
        }
      }

      /// The role ARIA's `word` names, where it names one (`"none"` and `"presentation"` are both [`Role::Presentation`], as in ARIA).
      pub fn from_aria(word: &str) -> Option<Role> {
        match word {
          $($name $(| $alias)* => Some(Role::$variant),)+
          _ => None,
        }
      }
    }
  };
}

roles! {
  /// A message that needs the user's attention at once.
  Alert = "alert",
  /// A dialog that tells of something that needs the user's attention.
  AlertDialog = "alertdialog",
  Application = "application",
  Article = "article",
  Banner = "banner",
  BlockQuote = "blockquote",
  Button = "button",
  /// A drawing surface whose items say what they are themselves (lurq's own, beyond ARIA).
  Canvas = "canvas",
  Caption = "caption",
  Cell = "cell",
  CheckBox = "checkbox",
  Code = "code",
  ColumnHeader = "columnheader",
  ComboBox = "combobox",
  Complementary = "complementary",
  ContentInfo = "contentinfo",
  Definition = "definition",
  Deletion = "deletion",
  Dialog = "dialog",
  Document = "document",
  Emphasis = "emphasis",
  Feed = "feed",
  Figure = "figure",
  Form = "form",
  /// A box that is nothing of itself: what holds others, for layout.
  Generic = "generic",
  Grid = "grid",
  GridCell = "gridcell",
  Group = "group",
  Heading = "heading",
  Image = "img" | "image",
  Insertion = "insertion",
  Link = "link",
  List = "list",
  ListBox = "listbox",
  ListItem = "listitem",
  Log = "log",
  Main = "main",
  Marquee = "marquee",
  Math = "math",
  Menu = "menu",
  MenuBar = "menubar",
  MenuItem = "menuitem",
  MenuItemCheckBox = "menuitemcheckbox",
  MenuItemRadio = "menuitemradio",
  Meter = "meter",
  Navigation = "navigation",
  /// Nothing to assistive tools: what it holds is read as though it held it itself (ARIA's `none` and
  /// `presentation`).
  Presentation = "none" | "presentation",
  Note = "note",
  Option = "option",
  Paragraph = "paragraph",
  ProgressBar = "progressbar",
  Radio = "radio",
  RadioGroup = "radiogroup",
  Region = "region",
  Row = "row",
  RowGroup = "rowgroup",
  RowHeader = "rowheader",
  ScrollBar = "scrollbar",
  Search = "search",
  SearchBox = "searchbox",
  Separator = "separator",
  Slider = "slider",
  SpinButton = "spinbutton",
  Status = "status",
  Strong = "strong",
  Subscript = "subscript",
  Superscript = "superscript",
  Switch = "switch",
  Tab = "tab",
  Table = "table",
  TabList = "tablist",
  TabPanel = "tabpanel",
  Term = "term",
  /// A text that is read: a label, a paragraph's words (ARIA has no role of its own for it).
  Text = "text",
  TextBox = "textbox",
  Time = "time",
  Timer = "timer",
  ToolBar = "toolbar",
  ToolTip = "tooltip",
  Tree = "tree",
  TreeGrid = "treegrid",
  TreeItem = "treeitem",
}

impl std::fmt::Display for Role {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_str(self.as_str())
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn every_role_reads_back_from_its_word() {
    for role in Role::ALL {
      assert_eq!(Role::from_aria(role.as_str()), Some(*role), "{role}");
    }
  }

  #[test]
  fn aria_aliases_name_one_role() {
    assert_eq!(Role::from_aria("presentation"), Some(Role::Presentation));
    assert_eq!(Role::from_aria("none"), Some(Role::Presentation));
    assert_eq!(Role::from_aria("img"), Some(Role::Image));
    assert_eq!(Role::from_aria("save-button"), None);
  }
}

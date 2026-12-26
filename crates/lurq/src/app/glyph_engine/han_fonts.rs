//! The font of Han characters, which Chinese, Japanese and Korean write with the same codes and draw differently.
//!
//! cosmic-text chooses it by the system's language alone, and kana always get the Japanese one: on a system that is
//! not in Japanese a Japanese line was drawn from two fonts, its kanji in the heavier strokes and the shapes of the
//! Chinese one (#450). A line that holds kana is Japanese, and what it has of East Asian characters is drawn from
//! the Japanese font, unless the font it is set in has them.

use cosmic_text::{
  Attrs, AttrsList, Fallback, Family, FontSystem,
  fontdb::{Database, Query, Stretch},
};
use unicode_script::{Script, UnicodeScript};

#[cfg(target_os = "ios")]
pub(super) const PLATFORM_FALLBACK: super::ios_fallback::IosFallback = super::ios_fallback::IosFallback;
#[cfg(not(target_os = "ios"))]
pub(super) const PLATFORM_FALLBACK: cosmic_text::PlatformFallback = cosmic_text::PlatformFallback;

/// The system's language as the fallback lists name the ones they know a Han font for. They match a whole tag, and
/// a system says its region too (`ja-JP`).
pub(super) fn fallback_locale(locale: &str) -> &str {
  let mut parts = locale.split(['-', '_', '.']);
  match parts.next() {
    Some("ja") => "ja",
    Some("ko") => "ko",
    Some("zh") if parts.clone().any(|part| part == "HK") => "zh-HK",
    Some("zh") if parts.any(|part| matches!(part, "Hant" | "TW" | "MO")) => "zh-TW",
    _ => locale,
  }
}

fn is_kana(ch: char) -> bool {
  matches!(ch.script(), Script::Hiragana | Script::Katakana)
}

/// A letter of a Japanese text, or a sign that stands among them: their punctuation, the mark of a long vowel, the
/// wide forms.
fn is_east_asian(ch: char) -> bool {
  matches!(ch, '\u{3000}'..='\u{30FF}' | '\u{FF00}'..='\u{FFEF}') || ch.script() == Script::Han || is_kana(ch)
}

/// Whether a line is a Japanese one whose font is to be chosen: it holds kana and Han characters.
pub(super) fn is_japanese(text: &str) -> bool {
  // Every kana starts with one of these bytes.
  text.bytes().any(|byte| matches!(byte, 0xE3 | 0xEF))
    && text.chars().any(is_kana)
    && text.chars().any(|ch| ch.script() == Script::Han)
}

fn japanese_family(db: &Database) -> Option<&'static str> {
  PLATFORM_FALLBACK
    .script_fallback(Script::Hiragana, "ja")
    .iter()
    .copied()
    .find(|family| {
      let families = [Family::Name(family)];
      db.query(&Query {
        families: &families,
        ..Query::default()
      })
      .is_some()
    })
}

/// Whether the font `attrs` ask for has `ch`.
fn has_glyph(fonts: &mut FontSystem, attrs: &Attrs, ch: char) -> bool {
  let face = fonts.db().query(&Query {
    families: &[attrs.family],
    weight: attrs.weight,
    stretch: Stretch::Normal,
    style: attrs.style,
  });
  face
    .and_then(|id| fonts.get_font(id, attrs.weight))
    .is_some_and(|font| font.as_swash().charmap().map(ch) != 0)
}

/// Gives the East Asian characters of a Japanese line the Japanese font in `attrs`. Whether it did.
pub(super) fn mark_japanese(text: &str, attrs: &mut AttrsList, fonts: &mut FontSystem) -> bool {
  let Some(family) = japanese_family(fonts.db()) else {
    return false;
  };
  let source = attrs.clone();
  // The stretches of one set of attributes, and whether each is given the Japanese font.
  let mut stretches: Vec<(std::ops::Range<usize>, bool)> = Vec::new();
  for (start, ch) in text.char_indices() {
    let end = start + ch.len_utf8();
    let of_one_look = stretches
      .last()
      .is_some_and(|(range, _)| source.get_span(range.start) == source.get_span(start));
    if of_one_look
      && ch.script() == Script::Inherited
      && let Some((range, _)) = stretches.last_mut()
    {
      range.end = end;
      continue;
    }
    let japanese = is_east_asian(ch) && !has_glyph(fonts, &source.get_span(start), ch);
    match stretches.last_mut() {
      Some((range, before)) if of_one_look && *before == japanese => range.end = end,
      _ => stretches.push((start..end, japanese)),
    }
  }
  if !stretches.iter().any(|(_, japanese)| *japanese) {
    return false;
  }
  // The others are spans of their own as well: cosmic-text takes what is in none for a part of the one before.
  for (range, japanese) in stretches {
    let look = source.get_span(range.start);
    let look = if japanese {
      look.family(Family::Name(family))
    } else {
      look
    };
    attrs.add_span(range, &look);
  }
  true
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn a_systems_language_is_named_as_the_lists_name_it() {
    for (system, named) in [
      ("ja-JP", "ja"),
      ("ja", "ja"),
      ("ko-KR", "ko"),
      ("zh-HK", "zh-HK"),
      ("zh-Hant-HK", "zh-HK"),
      ("zh-TW", "zh-TW"),
      ("zh-Hant-TW", "zh-TW"),
      ("zh-CN", "zh-CN"),
      ("zh-Hans-CN", "zh-Hans-CN"),
      ("uk-UA", "uk-UA"),
      ("en-US", "en-US"),
    ] {
      assert_eq!(fallback_locale(system), named, "{system}");
    }
  }

  #[test]
  fn only_a_line_with_kana_and_han_is_japanese() {
    assert!(is_japanese("日本語の漢字とカタカナ"));
    assert!(is_japanese("東京ﾀﾜｰ"));
    for other in ["漢字", "かな", "中文，标点。", "Save", "한국어 漢字", "・漢字"] {
      assert!(!is_japanese(other), "{other}");
    }
  }

  /// The families the glyphs of `text` are drawn from, on a system whose language is `locale`.
  #[cfg(windows)]
  fn drawn_from(locale: &str, text: &str) -> Vec<(String, String)> {
    use cosmic_text::{Buffer, Metrics, Shaping};

    use super::super::direction::ShapeMarked;

    let mut db = Database::new();
    for file in ["segoeui.ttf", "YuGothR.ttc", "msyh.ttc"] {
      db.load_font_file(format!("C:\\Windows\\Fonts\\{file}"))
        .expect("a font of Windows");
    }
    let mut fonts = super::super::platform_font_system(fallback_locale(locale).to_owned(), db);
    let mut buffer = Buffer::new(&mut fonts, Metrics::new(16.0, 24.0));
    buffer.set_text(
      text,
      &Attrs::new().family(Family::Name("Segoe UI")),
      Shaping::Advanced,
      None,
    );
    buffer.shape_marked(&mut fonts);
    buffer
      .layout_runs()
      .flat_map(|run| {
        run
          .glyphs
          .iter()
          .map(|glyph| (run.text[glyph.start..glyph.end].to_owned(), glyph.font_id))
          .collect::<Vec<_>>()
      })
      .map(|(text, id)| (text, fonts.db().face(id).unwrap().families[0].0.clone()))
      .collect()
  }

  #[cfg(windows)]
  #[test]
  fn a_japanese_line_is_drawn_from_one_font() {
    for (text, family) in drawn_from("en-US", "日本語の漢字とカタカナー。") {
      assert_eq!(family, "Yu Gothic", "{text}");
    }
    // The words of the font it is set in stay in it.
    for (text, family) in drawn_from("en-US", "Windowsの設定 OK") {
      let expected = if text.is_ascii() { "Segoe UI" } else { "Yu Gothic" };
      assert_eq!(family, expected, "{text}");
    }
  }

  #[cfg(windows)]
  #[test]
  fn han_alone_is_the_systems() {
    assert_eq!(drawn_from("en-US", "漢")[0].1, "Microsoft YaHei UI");
    assert_eq!(drawn_from("ja-JP", "漢")[0].1, "Yu Gothic");
  }
}

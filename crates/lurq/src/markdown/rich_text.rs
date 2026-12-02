/// The text a piece of HTML says: its tags left out, its line breaks kept, its entities as the characters they
/// name.
pub(crate) fn markdown_html_text(html: &str) -> String {
  let mut output = String::new();
  let mut in_tag = false;
  let mut chars = html.chars().peekable();
  while let Some(ch) = chars.next() {
    match ch {
      '<' => {
        let mut tag = String::new();
        while let Some(next) = chars.peek().copied() {
          if next == '>' {
            break;
          }
          tag.push(next);
          chars.next();
        }
        in_tag = true;
        if tag.trim_start().starts_with("br") && !output.ends_with('\n') {
          output.push('\n');
        }
      }
      '>' if in_tag => in_tag = false,
      '&' if !in_tag => {
        let entity = read_html_entity(&mut chars);
        match entity.as_deref() {
          Some("amp") => output.push('&'),
          Some("lt") => output.push('<'),
          Some("gt") => output.push('>'),
          Some("quot") => output.push('"'),
          Some("apos") => output.push('\''),
          Some("nbsp") => output.push(' '),
          Some(other) => {
            output.push('&');
            output.push_str(other);
            output.push(';');
          }
          None => output.push('&'),
        }
      }
      _ if !in_tag => output.push(ch),
      _ => {}
    }
  }
  output
}

fn read_html_entity(chars: &mut std::iter::Peekable<std::str::Chars<'_>>) -> Option<String> {
  let mut entity = String::new();
  while let Some(ch) = chars.peek().copied() {
    if ch == ';' {
      chars.next();
      return Some(entity);
    }
    if entity.len() >= 12 || ch.is_whitespace() || ch == '<' || ch == '&' {
      return None;
    }
    entity.push(ch);
    chars.next();
  }
  None
}

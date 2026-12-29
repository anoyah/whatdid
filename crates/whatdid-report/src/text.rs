use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};
pub(super) fn safe(s: &str, ascii: bool) -> String {
    let mut out = String::new();
    for c in s.chars() {
        if c.is_control()
            || matches!(c,'\u{2028}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            || (ascii && !c.is_ascii())
        {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

pub(super) fn fit(s: &str, width: usize, ascii: bool) -> String {
    if s.width() <= width {
        return s.to_owned();
    }
    let suffix = if ascii { "." } else { "…" };
    let mut remaining = width.saturating_sub(1);
    let mut out = String::new();
    for c in s.chars() {
        let size = c.width().unwrap_or(0);
        if size > remaining {
            break;
        }
        remaining -= size;
        out.push(c);
    }
    out.push_str(suffix);
    out
}

pub(super) fn style(text: String, color: bool, code: u8) -> String {
    if color {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text
    }
}

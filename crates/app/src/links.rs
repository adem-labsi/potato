//! Which addresses in messages become links: the web, and the user's own files on the hub.

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

pub fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.!~*'()".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) => {
                out.push(v);
                i += 3;
            }
            None => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

/// `hub:<root>:<encoded path>`, resolved by the UI.
pub fn hub_href(root: &str, rel: &str) -> String {
    format!("hub:{root}:{}", encode(rel))
}

/// A link target from a message: web addresses and the user's own files only (never javascript: etc.).
pub fn safe_href(href: &str, me: &str) -> Option<String> {
    let low = href.to_ascii_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") || low.starts_with("mailto:") {
        return Some(href.to_string());
    }
    let path = decode(if low.starts_with("file://") { &href[7..] } else { href });
    if let Some(rel) = path.strip_prefix(&format!("/users/{me}/")) {
        return Some(hub_href("me", rel));
    }
    path.strip_prefix("/shared/").map(|rel| hub_href("shared", rel))
}

fn path_end(s: &str) -> usize {
    s.find(|c: char| c.is_whitespace() || "`'\"()<>]".contains(c)).unwrap_or(s.len())
}

/// Length of the hub path at the start of `s`, with its root and the path inside it.
fn hub_path<'a>(s: &'a str, me: &str) -> Option<(usize, &'static str, &'a str)> {
    let (root, prefix) = if s.starts_with("/shared/") {
        ("shared", "/shared/".len())
    } else {
        let p = format!("/users/{me}/");
        if !s.starts_with(&p) {
            return None;
        }
        ("me", p.len())
    };
    let mut end = path_end(s);
    while end > prefix && ".,;:".contains(s.as_bytes()[end - 1] as char) {
        end -= 1;
    }
    let rel = s.get(prefix..end)?;
    // only things that look like files: a short extension at the end (text after it isn't part of the path)
    let dot = rel.rfind('.')?;
    let ext = rel[dot + 1..].bytes().take_while(u8::is_ascii_alphanumeric).count().min(6);
    if ext == 0 || dot == 0 {
        return None;
    }
    let rel = &rel[..dot + 1 + ext];
    Some((prefix + rel.len(), root, rel))
}

/// Escaped text with links for hub paths and (with `web`) bare web addresses.
pub fn linkify(text: &str, me: &str, web: bool) -> String {
    let mut out = String::new();
    let mut last = 0;
    let mut i = 0;
    let boundary = |i: usize| i == 0 || !text.as_bytes()[i - 1].is_ascii_alphanumeric();
    while i < text.len() {
        if !text.is_char_boundary(i) {
            i += 1;
            continue;
        }
        let rest = &text[i..];
        let hit = if rest.starts_with('/') {
            hub_path(rest, me).map(|(n, root, rel)| (n, hub_href(root, rel)))
        } else if web && rest.starts_with("http") && boundary(i) && (rest.starts_with("http://") || rest.starts_with("https://")) {
            let mut n = path_end(rest);
            while n > 0 && ".,;:!?*_".contains(rest.as_bytes()[n - 1] as char) {
                n -= 1;
            }
            (n > 8).then(|| (n, rest[..n].to_string()))
        } else {
            None
        };
        if let Some((n, href)) = hit {
            out.push_str(&escape(&text[last..i]));
            out.push_str(&anchor(&href, &escape(&text[i..i + n])));
            i += n;
            last = i;
        } else {
            i += 1;
        }
    }
    out.push_str(&escape(&text[last..]));
    out
}

pub fn anchor(href: &str, inner: &str) -> String {
    format!("<a href=\"{}\" style=\"color:#6f9bff;\">{inner}</a>", escape(href))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links() {
        let h = linkify("see /users/ann/projects/x/a b.png and /users/ann/r.pdf. /users/bob/s.txt <b>", "ann", false);
        assert!(h.contains("hub:me:r.pdf\""), "{h}");
        assert!(!h.contains("bob/s.txt\""));
        assert!(h.ends_with("&lt;b&gt;"));
        assert!(linkify("go to https://a.io/x, ok", "a", true).contains("href=\"https://a.io/x\""));
        assert_eq!(safe_href("javascript:alert(1)", "a"), None);
        assert_eq!(safe_href("/users/a/x%20y.png", "a").as_deref(), Some("hub:me:x%20y.png"));
        assert_eq!(safe_href("/users/b/x.png", "a"), None);
        linkify("é/shared/ü.png ☃", "a", true);
    }
}

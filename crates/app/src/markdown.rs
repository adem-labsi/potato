//! Agents' Markdown as a flat list of blocks the UI draws natively. Raw HTML in a reply is shown as text.
use crate::links::{anchor, escape, linkify, safe_href};
use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd, TextMergeStream};
use serde_json::{json, Value};

const CODE: &str = "<span style=\"font-family:'ComicShannsMono Nerd Font Mono','JetBrains Mono',monospace;background-color:#101010;\">";

struct Out<'a> {
    me: &'a str,
    rows: Vec<Value>,
    html: String,
    /// open lists: next number, or None for bullets
    lists: Vec<Option<u64>>,
    /// marker of the item whose first block hasn't been written yet
    marker: Option<String>,
    quote: usize,
    link: Vec<bool>,
}

impl Out<'_> {
    fn push(&mut self, mut row: Value) {
        let o = row.as_object_mut().unwrap();
        if !self.lists.is_empty() {
            o.insert("ind".into(), json!(self.lists.len()));
        }
        if let Some(m) = self.marker.take() {
            o.insert("mark".into(), json!(m));
        }
        if self.quote > 0 {
            o.insert("quote".into(), json!(self.quote));
        }
        self.rows.push(row);
    }
    fn flush(&mut self) {
        let html = std::mem::take(&mut self.html);
        if !html.trim().is_empty() {
            self.push(json!({"t": "p", "html": html}));
        }
    }
}

pub fn blocks(text: &str, me: &str) -> Vec<Value> {
    let opts = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS;
    let mut o = Out { me, rows: vec![], html: String::new(), lists: vec![], marker: None, quote: 0, link: vec![] };
    let mut code: Option<(String, String)> = None;
    let mut raw = false;
    let mut image: Option<(String, String)> = None;
    let mut align: Vec<&'static str> = vec![];
    let mut table: Vec<Vec<Value>> = vec![];
    for ev in TextMergeStream::new(Parser::new_ext(text, opts)) {
        match ev {
            Event::Start(tag) => match tag {
                Tag::Paragraph => {}
                Tag::Heading { .. } => o.flush(),
                Tag::BlockQuote(_) => {
                    o.flush();
                    o.quote += 1;
                }
                Tag::CodeBlock(kind) => {
                    o.flush();
                    let lang = match kind {
                        CodeBlockKind::Fenced(l) => l.split_whitespace().next().unwrap_or("").to_string(),
                        CodeBlockKind::Indented => String::new(),
                    };
                    code = Some((lang, String::new()));
                }
                Tag::HtmlBlock => {
                    o.flush();
                    raw = true;
                }
                Tag::List(start) => {
                    o.flush();
                    o.lists.push(start);
                }
                Tag::Item => {
                    o.flush();
                    let m = match o.lists.last_mut() {
                        Some(Some(n)) => {
                            *n += 1;
                            format!("{}.", *n - 1)
                        }
                        _ => "•".to_string(),
                    };
                    o.marker = Some(m);
                }
                Tag::Table(a) => {
                    o.flush();
                    align = a
                        .iter()
                        .map(|a| match a {
                            Alignment::Center => "center",
                            Alignment::Right => "right",
                            _ => "left",
                        })
                        .collect();
                    table.clear();
                }
                Tag::TableHead | Tag::TableRow => table.push(vec![]),
                Tag::TableCell => o.html.clear(),
                Tag::Emphasis => o.html.push_str("<i>"),
                Tag::Strong => o.html.push_str("<span style=\"font-weight:600;\">"),
                Tag::Strikethrough => o.html.push_str("<s>"),
                Tag::Link { dest_url, .. } => {
                    let href = safe_href(&dest_url, me);
                    if let Some(h) = &href {
                        let a = anchor(h, "");
                        o.html.push_str(a.trim_end_matches("</a>"));
                    }
                    o.link.push(href.is_some());
                }
                Tag::Image { dest_url, .. } => image = Some((dest_url.to_string(), String::new())),
                _ => {}
            },
            Event::End(tag) => match tag {
                TagEnd::Paragraph => o.flush(),
                TagEnd::Heading(level) => {
                    let html = std::mem::take(&mut o.html);
                    let n = match level {
                        HeadingLevel::H1 => 1,
                        HeadingLevel::H2 => 2,
                        HeadingLevel::H3 => 3,
                        _ => 4,
                    };
                    o.push(json!({"t": "h", "level": n, "html": html}));
                }
                TagEnd::BlockQuote(_) => {
                    o.flush();
                    o.quote = o.quote.saturating_sub(1);
                }
                TagEnd::CodeBlock => {
                    if let Some((lang, t)) = code.take() {
                        let lang = if lang.is_empty() { "text".into() } else { lang };
                        o.push(json!({"t": "code", "lang": lang, "text": t.trim_end_matches('\n')}));
                    }
                }
                TagEnd::HtmlBlock => {
                    raw = false;
                    let t = std::mem::take(&mut o.html);
                    if !t.trim().is_empty() {
                        o.push(json!({"t": "p", "html": t.trim().trim_end_matches("<br>")}));
                    }
                }
                TagEnd::List(_) => {
                    o.flush();
                    o.lists.pop();
                }
                TagEnd::Item => {
                    o.flush();
                    if o.marker.is_some() {
                        o.push(json!({"t": "p", "html": ""}));
                    }
                }
                TagEnd::TableCell => {
                    let html = std::mem::take(&mut o.html);
                    if let Some(r) = table.last_mut() {
                        let a = align.get(r.len()).copied().unwrap_or("left");
                        r.push(json!({"html": html, "align": a}));
                    }
                }
                TagEnd::Table => {
                    let rows = std::mem::take(&mut table);
                    o.push(json!({"t": "table", "rows": rows}));
                }
                TagEnd::Emphasis => o.html.push_str("</i>"),
                TagEnd::Strong => o.html.push_str("</span>"),
                TagEnd::Strikethrough => o.html.push_str("</s>"),
                TagEnd::Link => {
                    if o.link.pop() == Some(true) {
                        o.html.push_str("</a>");
                    }
                }
                TagEnd::Image => {
                    if let Some((src, alt)) = image.take() {
                        match safe_href(&src, me) {
                            // the user's own pictures are shown; remote ones stay links (nothing is fetched)
                            Some(h) if (h.starts_with("hub:me:") || h.starts_with("hub:shared:")) && o.link.is_empty() && table.is_empty() => {
                                o.flush();
                                o.push(json!({"t": "img", "src": h, "alt": alt}));
                            }
                            Some(h) => {
                                let label = if alt.is_empty() { &src } else { &alt };
                                o.html.push_str(&anchor(&h, &escape(label)));
                            }
                            None => o.html.push_str(&escape(&alt)),
                        }
                    }
                }
                _ => {}
            },
            Event::Text(t) => {
                if let Some((_, c)) = &mut code {
                    c.push_str(&t);
                } else if let Some((_, alt)) = &mut image {
                    alt.push_str(&t);
                } else if o.link.is_empty() {
                    let h = linkify(&t, o.me, true);
                    o.html.push_str(&h);
                } else {
                    o.html.push_str(&escape(&t));
                }
            }
            Event::Code(t) => {
                if let Some((_, alt)) = &mut image {
                    alt.push_str(&t);
                } else {
                    let inner = if o.link.is_empty() { linkify(&t, o.me, false) } else { escape(&t) };
                    o.html.push_str(&format!("{CODE}&nbsp;{inner}&nbsp;</span>"));
                }
            }
            Event::Html(t) | Event::InlineHtml(t) => {
                let h = escape(&t).replace('\n', "<br>");
                o.html.push_str(&h);
                if !raw {
                    continue;
                }
            }
            Event::SoftBreak | Event::HardBreak => o.html.push_str("<br>"),
            Event::Rule => {
                o.flush();
                o.push(json!({"t": "hr"}));
            }
            Event::TaskListMarker(on) => o.marker = Some(if on { "☑" } else { "☐" }.into()),
            _ => {}
        }
    }
    o.flush();
    o.rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_blocks_and_never_html() {
        let r = blocks("# Hi\n\na **b** <script>x</script>\nnext\n\n- one\n  - two\n- [x] done\n\n1. n\n\n```rs\nfn x() {}\n```\n\n| a | b |\n|:-:|--:|\n| `/users/me/a.txt` | 2 |\n\n> q\n\n<div onclick=1>\n\n![p](/users/me/p_1_2.png) [x](javascript:1)\n", "me");
        let s = serde_json::to_string(&r).unwrap();
        assert!(s.contains("&lt;script&gt;") && !s.contains("<script"), "{s}");
        assert!(!s.contains("<div") && !s.contains("javascript"), "{s}");
        assert_eq!(r.iter().map(|x| x["t"].as_str().unwrap()).collect::<String>(), "hpppppcodetableppimgp");
        assert_eq!(r[3]["ind"], 2);
        assert_eq!(r[4]["mark"], "☑");
        assert_eq!(r[5]["mark"], "1.");
        assert_eq!(r[8]["quote"], 1);
        assert!(s.contains("hub:me:a.txt"));
        assert_eq!(r[7]["rows"][1][1]["align"], "right");
    }
}

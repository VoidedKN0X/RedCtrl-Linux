// SPDX-License-Identifier: GPL-3.0-only
//! Reddit's markdown, as the HTML Reddit renders it (body_html, selftext_html, description_html),
//! turned into blocks the app draws with GTK: paragraphs as Pango markup (bold, italics, strike,
//! superscript, code, links, spoilers), headings, quotes, lists, code blocks, tables and rules.
//! Only the tags Reddit's renderer makes are understood; anything else is shown as its text.

/// One block of text.
#[derive(Clone, Debug, PartialEq)]
pub enum Block {
    /// Pango markup; spoilers are `<a href="spoiler:N">` and shown hidden until tapped.
    Para(String),
    Heading(u8, String),
    Quote(Vec<Block>),
    List { ordered: bool, start: u32, items: Vec<Vec<Block>> },
    Code(String),
    /// Rows of cells (markup); the first row is the header.
    Table(Vec<Vec<String>>),
    Rule,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Open(String, Vec<(String, String)>),
    Close(String),
    Text(String),
}

/// Decodes &amp; &lt; &gt; &quot; &#39; &#x..; &nbsp; …
pub fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(p) = rest.find('&') {
        out.push_str(&rest[..p]);
        rest = &rest[p..];
        let end = rest.find(';').filter(|e| *e <= 10);
        let Some(e) = end else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..e];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" | "#39" => Some('\''),
            "nbsp" => Some('\u{a0}'),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32),
            _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[e + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn tokenize(html: &str) -> Vec<Tok> {
    let mut out = vec![];
    let mut rest = html;
    while !rest.is_empty() {
        if let Some(stripped) = rest.strip_prefix("<!--") {
            rest = stripped.find("-->").map(|e| &stripped[e + 3..]).unwrap_or("");
            continue;
        }
        if rest.starts_with('<') {
            let Some(end) = rest.find('>') else {
                out.push(Tok::Text(rest.to_string()));
                break;
            };
            let inner = &rest[1..end];
            rest = &rest[end + 1..];
            if let Some(name) = inner.strip_prefix('/') {
                out.push(Tok::Close(name.trim().to_lowercase()));
                continue;
            }
            let inner = inner.trim_end_matches('/');
            let (name, attrs) = inner.split_once(char::is_whitespace).unwrap_or((inner, ""));
            out.push(Tok::Open(name.to_lowercase(), parse_attrs(attrs)));
            continue;
        }
        let end = rest.find('<').unwrap_or(rest.len());
        out.push(Tok::Text(unescape(&rest[..end])));
        rest = &rest[end..];
    }
    out
}

fn parse_attrs(s: &str) -> Vec<(String, String)> {
    let mut out = vec![];
    let mut rest = s.trim();
    while !rest.is_empty() {
        let eq = rest.find('=');
        let sp = rest.find(char::is_whitespace);
        match (eq, sp) {
            (Some(e), sp) if sp.is_none_or(|s| e < s) => {
                let key = rest[..e].trim().to_lowercase();
                let after = rest[e + 1..].trim_start();
                let (val, next) = if let Some(q) = after.chars().next().filter(|c| *c == '"' || *c == '\'') {
                    let body = &after[1..];
                    let close = body.find(q).unwrap_or(body.len());
                    (&body[..close], body.get(close + 1..).unwrap_or(""))
                } else {
                    let close = after.find(char::is_whitespace).unwrap_or(after.len());
                    (&after[..close], &after[close..])
                };
                out.push((key, unescape(val)));
                rest = next.trim_start();
            }
            (_, Some(s)) => {
                out.push((rest[..s].to_lowercase(), String::new()));
                rest = rest[s..].trim_start();
            }
            _ => {
                out.push((rest.to_lowercase(), String::new()));
                break;
            }
        }
    }
    out
}

fn attr<'a>(attrs: &'a [(String, String)], k: &str) -> Option<&'a str> {
    attrs.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str())
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Makes relative Reddit links whole (/r/x, /u/y, r/x).
pub fn absolute(href: &str) -> String {
    if href.starts_with('/') {
        format!("https://www.reddit.com{href}")
    } else if href.starts_with("r/") || href.starts_with("u/") {
        format!("https://www.reddit.com/{href}")
    } else {
        href.to_string()
    }
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
    spoilers: u32,
}

const BLOCK_TAGS: [&str; 15] = ["p", "h1", "h2", "h3", "h4", "h5", "h6", "blockquote", "ul", "ol", "pre", "table", "hr", "div", "li"];

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    /// Blocks until `</stop>` (consumed) or the end.
    fn blocks(&mut self, stop: Option<&str>) -> Vec<Block> {
        let mut out = vec![];
        let mut loose = String::new();
        let flush = |loose: &mut String, out: &mut Vec<Block>| {
            let t = loose.trim().to_string();
            if !t.is_empty() {
                out.push(Block::Para(t));
            }
            loose.clear();
        };
        while let Some(tok) = self.peek().cloned() {
            match tok {
                Tok::Close(name) => {
                    self.pos += 1;
                    if Some(name.as_str()) == stop {
                        break;
                    }
                }
                Tok::Open(name, attrs) if BLOCK_TAGS.contains(&name.as_str()) => {
                    flush(&mut loose, &mut out);
                    self.pos += 1;
                    match name.as_str() {
                        "p" => {
                            let m = self.inline("p");
                            if !m.trim().is_empty() {
                                out.push(Block::Para(m.trim().to_string()));
                            }
                        }
                        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                            let level = name[1..].parse().unwrap_or(1);
                            let m = self.inline(&name);
                            out.push(Block::Heading(level, m.trim().to_string()));
                        }
                        "blockquote" => out.push(Block::Quote(self.blocks(Some("blockquote")))),
                        "ul" | "ol" => {
                            let start = attr(&attrs, "start").and_then(|s| s.parse().ok()).unwrap_or(1);
                            let items = self.items(&name);
                            out.push(Block::List { ordered: name == "ol", start, items });
                        }
                        "pre" => out.push(Block::Code(self.raw("pre"))),
                        "table" => out.push(Block::Table(self.table())),
                        "hr" => out.push(Block::Rule),
                        "div" => out.extend(self.blocks(Some("div"))),
                        // A stray <li>: its content as blocks.
                        _ => out.extend(self.blocks(Some("li"))),
                    }
                }
                _ => {
                    // Inline content outside a <p> (list items, table cells, quotes without p).
                    let m = self.inline_until_block(stop);
                    loose.push_str(&m);
                }
            }
        }
        flush(&mut loose, &mut out);
        out
    }

    fn items(&mut self, list: &str) -> Vec<Vec<Block>> {
        let mut items = vec![];
        while let Some(tok) = self.peek().cloned() {
            match tok {
                Tok::Open(n, _) if n == "li" => {
                    self.pos += 1;
                    items.push(self.blocks(Some("li")));
                }
                Tok::Close(n) if n == list => {
                    self.pos += 1;
                    break;
                }
                _ => self.pos += 1,
            }
        }
        items
    }

    fn table(&mut self) -> Vec<Vec<String>> {
        let mut rows: Vec<Vec<String>> = vec![];
        while let Some(tok) = self.peek().cloned() {
            self.pos += 1;
            match tok {
                Tok::Open(n, _) if n == "tr" => rows.push(vec![]),
                Tok::Open(n, _) if n == "td" || n == "th" => {
                    let m = self.inline(&n);
                    let m = if n == "th" { format!("<b>{}</b>", m.trim()) } else { m.trim().to_string() };
                    if let Some(r) = rows.last_mut() {
                        r.push(m);
                    }
                }
                Tok::Close(n) if n == "table" => break,
                _ => {}
            }
        }
        rows
    }

    /// The text inside `<pre>` as is (code blocks).
    fn raw(&mut self, stop: &str) -> String {
        let mut s = String::new();
        while let Some(tok) = self.peek().cloned() {
            self.pos += 1;
            match tok {
                Tok::Text(t) => s.push_str(&t),
                Tok::Close(n) if n == stop => break,
                _ => {}
            }
        }
        s.trim_end_matches('\n').to_string()
    }

    /// Inline markup until `</stop>` (consumed).
    fn inline(&mut self, stop: &str) -> String {
        let mut out = String::new();
        while let Some(tok) = self.peek().cloned() {
            if let Tok::Close(n) = &tok {
                if n == stop {
                    self.pos += 1;
                    break;
                }
            }
            if let Tok::Open(n, _) = &tok {
                // A block inside inline content (lists in a table cell never happen; be safe).
                if BLOCK_TAGS.contains(&n.as_str()) && n != "p" {
                    break;
                }
                if n == "p" {
                    self.pos += 1;
                    if !out.is_empty() {
                        out.push_str("\n\n");
                    }
                    continue;
                }
            }
            self.pos += 1;
            self.inline_tok(tok, &mut out);
        }
        out
    }

    /// Inline markup until a block tag or `</stop>` (not consumed).
    fn inline_until_block(&mut self, stop: Option<&str>) -> String {
        let mut out = String::new();
        while let Some(tok) = self.peek().cloned() {
            match &tok {
                Tok::Open(n, _) if BLOCK_TAGS.contains(&n.as_str()) => break,
                Tok::Close(n) if Some(n.as_str()) == stop || BLOCK_TAGS.contains(&n.as_str()) => break,
                _ => {}
            }
            self.pos += 1;
            self.inline_tok(tok, &mut out);
        }
        out
    }

    fn inline_tok(&mut self, tok: Tok, out: &mut String) {
        match tok {
            Tok::Text(t) => out.push_str(&esc(&t)),
            Tok::Open(n, attrs) => match n.as_str() {
                "strong" | "b" => out.push_str("<b>"),
                "em" | "i" => out.push_str("<i>"),
                "del" | "s" | "strike" => out.push_str("<s>"),
                "sup" => out.push_str("<sup>"),
                "sub" => out.push_str("<sub>"),
                "code" => out.push_str("<tt>"),
                "br" => out.push('\n'),
                "img" => {
                    if let Some(src) = attr(&attrs, "src") {
                        out.push_str(&format!("<a href=\"{}\">[{}]</a>", esc(&absolute(src)), esc(attr(&attrs, "alt").filter(|a| !a.is_empty()).unwrap_or("image"))));
                    }
                }
                "a" => {
                    let href = attr(&attrs, "href").unwrap_or("");
                    out.push_str(&format!("<a href=\"{}\">", esc(&absolute(href)).replace('"', "&quot;")));
                }
                "span" if attr(&attrs, "class").is_some_and(|c| c.contains("md-spoiler-text")) => {
                    self.spoilers += 1;
                    // Shown hidden; the label reveals it when the link is tapped.
                    out.push_str(&format!("<a href=\"spoiler:{}\"><span class=\"spoiler\">", self.spoilers));
                    let inner = self.inline("span");
                    out.push_str(&inner);
                    out.push_str("</span></a>");
                }
                _ => {}
            },
            Tok::Close(n) => match n.as_str() {
                "strong" | "b" => out.push_str("</b>"),
                "em" | "i" => out.push_str("</i>"),
                "del" | "s" | "strike" => out.push_str("</s>"),
                "sup" => out.push_str("</sup>"),
                "sub" => out.push_str("</sub>"),
                "code" => out.push_str("</tt>"),
                "a" => out.push_str("</a>"),
                _ => {}
            },
        }
    }
}

/// Reddit's rendered HTML as blocks.
pub fn parse(html: &str) -> Vec<Block> {
    let mut p = Parser { toks: tokenize(html.trim()), pos: 0, spoilers: 0 };
    let blocks = p.blocks(None);
    blocks
}

/// Plain markdown text as blocks, for when there is no HTML (an edit just sent, drafts).
pub fn from_plain(md: &str) -> Vec<Block> {
    md.split("\n\n").map(str::trim).filter(|s| !s.is_empty()).map(|s| Block::Para(esc(s))).collect()
}

/// The plain text of markup (for notifications and previews).
pub fn plain(markup: &str) -> String {
    let mut out = String::new();
    for t in tokenize(markup) {
        if let Tok::Text(s) = t {
            out.push_str(&s);
        }
    }
    out
}

/// GTK labels take Pango markup plus <a href>: checks it would show (not as plain text).
pub fn valid_markup(m: &str) -> bool {
    let mut out = String::with_capacity(m.len());
    let mut rest = m;
    while let Some(p) = rest.find("<a ") {
        out.push_str(&rest[..p]);
        rest = rest[p..].find('>').map(|e| &rest[p + e + 1..]).unwrap_or("");
    }
    out.push_str(rest);
    gtk::pango::parse_markup(&out.replace("</a>", ""), '\0').is_ok()
}

/// Spoilers in `markup` shown (the ones in `revealed`) or hidden (the rest): hidden ones become
/// blocks of the same width in one colour.
pub fn spoilers(markup: &str, revealed: &[u32], hidden_style: &str) -> String {
    let mut out = String::new();
    let mut rest = markup;
    while let Some(p) = rest.find("<a href=\"spoiler:") {
        out.push_str(&rest[..p]);
        let after = &rest[p + 17..];
        let q = after.find('"').unwrap_or(0);
        let n: u32 = after[..q].parse().unwrap_or(0);
        let open_end = after.find('>').map(|e| e + 1).unwrap_or(0);
        let body_start = &after[open_end..];
        let span_open = "<span class=\"spoiler\">";
        let body = body_start.strip_prefix(span_open).unwrap_or(body_start);
        let close = body.find("</span></a>").unwrap_or(body.len());
        let inner = &body[..close];
        if revealed.contains(&n) {
            out.push_str(&format!("<span underline=\"single\">{inner}</span>"));
        } else {
            out.push_str(&format!("<a href=\"spoiler:{n}\"><span {hidden_style}>{inner}</span></a>"));
        }
        rest = body.get(close + "</span></a>".len()..).unwrap_or("");
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paragraphs_and_inline() {
        let b = parse("<!-- SC_OFF --><div class=\"md\"><p>Hello <strong>bold</strong> &amp; <em>it</em> <a href=\"/r/rust\">r/rust</a> <code>x&lt;y</code></p>\n<p>Two<br/>lines</p></div><!-- SC_ON -->");
        assert_eq!(b.len(), 2);
        assert_eq!(b[0], Block::Para("Hello <b>bold</b> &amp; <i>it</i> <a href=\"https://www.reddit.com/r/rust\">r/rust</a> <tt>x&lt;y</tt>".into()));
        assert_eq!(b[1], Block::Para("Two\nlines".into()));
    }

    #[test]
    fn spoiler_and_lists() {
        let b = parse("<div class=\"md\"><p>a <span class=\"md-spoiler-text\">secret</span> b</p><ul><li>one</li><li><p>two</p><ol start=\"3\"><li>x</li></ol></li></ul></div>");
        let Block::Para(p) = &b[0] else { panic!() };
        assert!(p.contains("spoiler:1"));
        assert!(spoilers(p, &[], "bgcolor=\"#000\" color=\"#000\"").contains("bgcolor"));
        assert!(spoilers(p, &[1], "x").contains("<span underline=\"single\">secret</span>"));
        let Block::List { ordered, items, .. } = &b[1] else { panic!("{:?}", b[1]) };
        assert!(!ordered);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0], vec![Block::Para("one".into())]);
        assert!(matches!(&items[1][1], Block::List { ordered: true, start: 3, .. }));
    }

    #[test]
    fn code_quote_table() {
        let b = parse("<div class=\"md\"><pre><code>fn main() {\n  1 &lt; 2\n}\n</code></pre><blockquote><p>quoted</p></blockquote><table><thead><tr><th>A</th><th>B</th></tr></thead><tbody><tr><td>1</td><td><em>2</em></td></tr></tbody></table><hr/><h2>Title</h2></div>");
        assert_eq!(b[0], Block::Code("fn main() {\n  1 < 2\n}".into()));
        assert_eq!(b[1], Block::Quote(vec![Block::Para("quoted".into())]));
        assert_eq!(b[2], Block::Table(vec![vec!["<b>A</b>".into(), "<b>B</b>".into()], vec!["1".into(), "<i>2</i>".into()]]));
        assert_eq!(b[3], Block::Rule);
        assert_eq!(b[4], Block::Heading(2, "Title".into()));
    }

    #[test]
    fn entities() {
        assert_eq!(unescape("a &amp; b &#39;c&#x27; &gt; &bogus; &"), "a & b 'c' > &bogus; &");
        assert_eq!(plain("<b>x</b> &amp; y"), "x & y");
    }
}

#[cfg(test)]
mod markup_tests {
    use super::*;

    #[test]
    fn pango_accepts_everything() {
        let html = "<div class=\"md\"><p>This post has <strong>bold</strong>, <em>italics</em>, <del>strike</del>, <code>inline code</code>, a <a href=\"https://example.org/docs\">link</a>, a link to <a href=\"/r/gtkdev\">r/gtkdev</a> and a <span class=\"md-spoiler-text\">hidden spoiler</span>.</p></div>";
        let Block::Para(m) = &parse(html)[0] else { panic!() };
        for r in [vec![], vec![1]] {
            let s = spoilers(m, &r, "bgcolor=\"#6B6470\" fgcolor=\"#6B6470\"");
            assert!(valid_markup(&s), "{s}");
        }
    }
}

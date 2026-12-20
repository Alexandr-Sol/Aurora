//! Steam's BBCode and HTML (Workshop descriptions, guides, forum posts,
//! news) laid out natively: text with clickable links, headings, quotes,
//! lists, tables, code, spoilers, images and video thumbnails.
//!
//! Plain inline text styling follows `ui::widgets::markup`; this adds the
//! block parts (pictures, quotes) and links, which a single label can't do.

use egui::text::{LayoutJob, TextFormat};
use egui::{Align2, Color32, CornerRadius, Sense, Stroke, Ui, vec2};
use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;
use ui::{Theme, icons, widgets as w};

#[derive(Debug, Clone, PartialEq)]
pub enum Block {
    Para(Vec<Span>),
    Image(String),
    /// A YouTube video id.
    Video(String),
    /// A standalone YouTube link rendered as a compact horizontal card.
    YoutubeCard {
        id: String,
        url: String,
    },
    Button {
        label: String,
        url: String,
    },
    Expand {
        title: String,
        blocks: Vec<Block>,
    },
    Carousel(Vec<String>),
    Table(Vec<Vec<(String, bool)>>),
    AppCard {
        app_id: u32,
        url: String,
    },
    Quote(Vec<Block>),
    Code(String),
    Hr,
}

/// What the user clicked inside rendered rich content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Click {
    Link(String),
    Image(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Span {
    pub text: String,
    pub style: Style,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    /// 1–3 for headings.
    pub heading: u8,
    pub spoiler: bool,
    pub dim: bool,
    pub color: Option<Color32>,
    /// Index into [`Doc::links`].
    pub link: Option<usize>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Doc {
    pub blocks: Vec<Block>,
    pub links: Vec<String>,
}

/// What an opened tag changed, so its closing tag can undo it.
#[derive(Debug, Clone, PartialEq)]
enum Kind {
    Inline,
    Quote,
    Expand(String),
    Carousel,
    List {
        ordered: bool,
        n: u32,
    },
    /// A `[url]x[/url]` whose target is its text.
    BareUrl(usize),
}

struct Open {
    name: String,
    prev: Style,
    kind: Kind,
}

struct Parser {
    html: bool,
    /// Finished blocks, one list per open quote (root first).
    frames: Vec<Vec<Block>>,
    para: Vec<Span>,
    style: Style,
    open: Vec<Open>,
    links: Vec<String>,
    after_bullet: bool,
}

impl Parser {
    fn in_list(&self) -> bool {
        self.open
            .iter()
            .any(|o| matches!(o.kind, Kind::List { .. }))
    }

    fn push_span(&mut self, s: String, style: Style) {
        if s.is_empty() {
            return;
        }
        match self.para.last_mut() {
            Some(last) if last.style == style => last.text.push_str(&s),
            _ => self.para.push(Span { text: s, style }),
        }
    }

    fn text(&mut self, s: &str) {
        if s.is_empty() {
            return;
        }
        let mut s = decode(s);
        if self.html {
            // HTML ignores source line breaks; `<br>` makes them.
            s = s.replace(['\r', '\n', '\t'], " ");
            while s.contains("  ") {
                s = s.replace("  ", " ");
            }
            let at_line_start = self
                .para
                .last()
                .map(|p| p.text.ends_with('\n'))
                .unwrap_or(true);
            if at_line_start {
                s = s.trim_start().to_string();
            }
            if s.is_empty() {
                return;
            }
        } else {
            s = s.replace("\r\n", "\n").replace('\r', "\n");
            while s.contains("\n\n\n") {
                s = s.replace("\n\n\n", "\n\n");
            }
        }
        self.after_bullet = false;
        if self.style.link.is_none() && (s.contains("https://") || s.contains("http://")) {
            let mut rest = s.as_str();
            while let Some(pos) = [rest.find("https://"), rest.find("http://")]
                .into_iter()
                .flatten()
                .min()
            {
                let prefix = &rest[..pos];
                let after = &rest[pos..];
                let end = after
                    .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\''))
                    .unwrap_or(after.len());
                let raw_url = &after[..end];
                let clean = raw_url.trim_end_matches(['.', ',', ')', ']', ';', '!', '?']);
                let line_start_ok = if let Some(nl) = prefix.rfind('\n') {
                    prefix[nl + 1..].chars().all(|c| c == ' ' || c == '\t')
                } else {
                    prefix.chars().all(|c| c == ' ' || c == '\t')
                        && self.para.last().is_none_or(|p| p.text.ends_with('\n'))
                };
                let suffix = &after[end..];
                let after_ws = suffix.trim_start_matches([' ', '\t']);
                let line_end_ok = after_ws.is_empty() || after_ws.starts_with('\n');
                if self.style.heading == 0
                    && !self.in_list()
                    && line_start_ok
                    && line_end_ok
                    && raw_url == clean
                    && crate::links::validate_http_url(clean).is_some()
                    && let Some(id) = youtube_id(clean)
                {
                    self.push_span(prefix.to_string(), self.style);
                    self.push_block(Block::YoutubeCard {
                        id,
                        url: clean.to_string(),
                    });
                    rest = after_ws.strip_prefix('\n').unwrap_or(after_ws);
                    continue;
                }
                self.push_span(prefix.to_string(), self.style);
                if crate::links::validate_http_url(clean).is_some() {
                    let i = self.link(clean);
                    self.push_span(
                        clean.to_string(),
                        Style {
                            link: Some(i),
                            ..self.style
                        },
                    );
                    let trail = &raw_url[clean.len()..];
                    self.push_span(trail.to_string(), self.style);
                } else {
                    self.push_span(raw_url.to_string(), self.style);
                }
                rest = suffix;
            }
            self.push_span(rest.to_string(), self.style);
        } else {
            self.push_span(s, self.style);
        }
    }

    fn newline(&mut self) {
        if !self.para.is_empty() {
            let style = Style {
                link: None,
                spoiler: false,
                ..self.style
            };
            match self.para.last_mut() {
                Some(last) if last.style == style => last.text.push('\n'),
                _ => self.para.push(Span {
                    text: "\n".into(),
                    style,
                }),
            }
        }
    }

    /// A line break unless we're already at the start of a line.
    fn line(&mut self) {
        if self.para.last().is_some_and(|p| !p.text.ends_with('\n')) {
            self.newline();
        }
    }

    fn flush(&mut self) {
        let mut spans = std::mem::take(&mut self.para);
        // Trim blank lines around the paragraph.
        while spans.last().is_some_and(|s| s.text.trim().is_empty()) {
            spans.pop();
        }
        if let Some(last) = spans.last_mut() {
            last.text = last.text.trim_end().to_string();
        }
        while spans.first().is_some_and(|s| s.text.trim().is_empty()) {
            spans.remove(0);
        }
        if let Some(first) = spans.first_mut() {
            first.text = first.text.trim_start_matches(['\n', ' ']).to_string();
        }
        if spans.len() == 1
            && spans[0].style.heading == 0
            && let Some(link_idx) = spans[0].style.link
            && let Some(url) = self.links.get(link_idx)
            && spans[0].text.trim() == url.trim()
            && let Some(id) = youtube_id(url)
        {
            self.block(Block::YoutubeCard {
                id,
                url: url.clone(),
            });
            return;
        }
        if !spans.is_empty() {
            self.block(Block::Para(spans));
        }
    }

    fn block(&mut self, b: Block) {
        if let Some(f) = self.frames.last_mut() {
            f.push(b);
        }
    }

    fn push_block(&mut self, b: Block) {
        self.flush();
        self.block(b);
    }

    fn link(&mut self, url: &str) -> usize {
        self.links.push(unwrap_link(url));
        self.links.len() - 1
    }

    fn opened(&mut self, name: &str, kind: Kind) {
        self.open.push(Open {
            name: name.to_string(),
            prev: self.style,
            kind,
        });
    }

    fn close(&mut self, name: &str) {
        let Some(at) = self.open.iter().rposition(|o| o.name == name) else {
            return;
        };
        // Close anything left open inside it too.
        while self.open.len() > at {
            let o = self.open.pop().unwrap();
            match o.kind {
                Kind::Quote => {
                    self.flush();
                    if self.frames.len() > 1 {
                        let inner = self.frames.pop().unwrap();
                        self.block(Block::Quote(inner));
                    }
                }
                Kind::Expand(title) => {
                    self.flush();
                    if self.frames.len() > 1 {
                        let blocks = self.frames.pop().unwrap();
                        self.block(Block::Expand { title, blocks });
                    }
                }
                Kind::Carousel => {
                    self.flush();
                    if self.frames.len() > 1 {
                        let inner = self.frames.pop().unwrap();
                        let urls: Option<Vec<String>> = inner
                            .iter()
                            .map(|b| match b {
                                Block::Image(u) => Some(u.clone()),
                                _ => None,
                            })
                            .collect();
                        match urls {
                            Some(u) if u.len() >= 2 => self.block(Block::Carousel(u)),
                            _ => {
                                for b in inner {
                                    self.block(b);
                                }
                            }
                        }
                    }
                }
                Kind::List { .. } => self.flush(),
                Kind::BareUrl(i) => {
                    // `[url]https://…[/url]`: the text is the address.
                    let text: String = self
                        .para
                        .iter()
                        .rev()
                        .take_while(|s| s.style.link == Some(i))
                        .map(|s| s.text.as_str())
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect();
                    if let Some(l) = self.links.get_mut(i) {
                        *l = unwrap_link(text.trim());
                    }
                }
                Kind::Inline => {}
            }
            self.style = o.prev;
        }
    }

    fn list_item(&mut self) {
        self.line();
        let bullet = match self.open.iter_mut().rev().find_map(|o| {
            if let Kind::List { ordered, n } = &mut o.kind {
                Some((ordered, n))
            } else {
                None
            }
        }) {
            Some((true, n)) => {
                *n += 1;
                format!("{n}. ")
            }
            _ => "•  ".to_string(),
        };
        let style = self.style;
        self.style = Style {
            link: None,
            ..style
        };
        self.text_raw(&bullet);
        self.style = style;
        self.after_bullet = true;
    }

    fn text_raw(&mut self, s: &str) {
        match self.para.last_mut() {
            Some(last) if last.style == self.style => last.text.push_str(s),
            _ => self.para.push(Span {
                text: s.to_string(),
                style: self.style,
            }),
        }
    }
}

/// Undo Steam's link filter (`/linkfilter/?u=…`) so links show their target.
pub fn unwrap_link(url: &str) -> String {
    let url = decode(url.trim());
    for key in ["linkfilter/?u=", "linkfilter/?url="] {
        if let Some(i) = url.find(key) {
            let target = &url[i + key.len()..];
            return percent_decode(target.split('&').next().unwrap_or(target));
        }
    }
    url
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Some(b) = std::str::from_utf8(&bytes[i + 1..i + 3])
                .ok()
                .and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                out.push(b);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn decode(s: &str) -> String {
    client::hub::decode(s)
}

/// An HTML attribute's value.
fn attr(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name).map(|i| i + from) {
        let before_ok = i == 0 || lower.as_bytes()[i - 1].is_ascii_whitespace();
        let rest = &tag[i + name.len()..];
        let rest_trim = rest.trim_start();
        if before_ok && rest_trim.starts_with('=') {
            let v = rest_trim[1..].trim_start();
            let (q, body) = match v.chars().next() {
                Some(c @ ('"' | '\'')) => (Some(c), &v[1..]),
                _ => (None, v),
            };
            let end = match q {
                Some(q) => body.find(q).unwrap_or(body.len()),
                None => body.find([' ', '>']).unwrap_or(body.len()),
            };
            return Some(body[..end].to_string());
        }
        from = i + name.len();
    }
    None
}

fn youtube_id(s: &str) -> Option<String> {
    for key in [
        "youtube.com/embed/",
        "youtube.com/watch?v=",
        "youtu.be/",
        "youtube-nocookie.com/embed/",
    ] {
        if let Some(i) = s.find(key) {
            let id: String = s[i + key.len()..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            if crate::links::valid_youtube_id(&id).is_some() && id.len() >= 6 {
                return Some(id);
            }
        }
    }
    None
}

fn parse_color(v: &str) -> Option<Color32> {
    let v = v
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .trim_start_matches('#');
    let n = u32::from_str_radix(v.get(..6)?, 16).ok()?;
    Some(Color32::from_rgb((n >> 16) as u8, (n >> 8) as u8, n as u8))
}

/// Parse Steam markup: BBCode (`[b]`, `[url=…]`, `[img]`, `[quote]`, `[list]`,
/// `[table]`, `[previewyoutube]`) and the HTML Steam renders it to.
pub fn parse(src: &str) -> Doc {
    let lower_src = src.to_ascii_lowercase();
    let html = [
        "<br",
        "<div",
        "<p>",
        "<a ",
        "<img",
        "<span",
        "<blockquote",
        "<ul",
    ]
    .iter()
    .any(|t| lower_src.contains(t));
    let mut p = Parser {
        html,
        frames: vec![Vec::new()],
        para: Vec::new(),
        style: Style::default(),
        open: Vec::new(),
        links: Vec::new(),
        after_bullet: false,
    };
    let mut rest = src;
    while !rest.is_empty() {
        let Some(at) = rest.find(['[', '<']) else {
            p.text(rest);
            break;
        };
        p.text(&rest[..at]);
        let bracket = rest.as_bytes()[at] == b'[';
        let close_ch = if bracket { ']' } else { '>' };
        let Some(end) = rest[at..].find(close_ch).map(|e| e + at) else {
            p.text(&rest[at..]);
            break;
        };
        let tag = &rest[at + 1..end];
        let after = &rest[end + 1..];
        let lower = tag.to_ascii_lowercase();
        let closing = lower.starts_with('/');
        let name: String = lower
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '*')
            .collect();
        if bracket {
            match handle_bbcode(&mut p, &name, tag, closing, after) {
                Some(skip) => rest = &after[skip..],
                None => {
                    // Not a tag: keep the bracket as text.
                    p.text(&rest[at..at + 1]);
                    rest = &rest[at + 1..];
                }
            }
        } else {
            if name.is_empty() && !lower.starts_with("!--") {
                p.text(&rest[at..at + 1]);
                rest = &rest[at + 1..];
                continue;
            }
            rest = &after[handle_html(&mut p, &name, tag, closing, after)..];
        }
    }
    p.flush();
    // Close quotes left open.
    while p.frames.len() > 1 {
        let inner = p.frames.pop().unwrap();
        p.block(Block::Quote(inner));
    }
    Doc {
        blocks: p.frames.pop().unwrap_or_default(),
        links: p.links,
    }
}

/// Handles one BBCode tag; returns how much of `after` it used, or `None`
/// if it isn't a tag.
fn handle_bbcode(
    p: &mut Parser,
    name: &str,
    tag: &str,
    closing: bool,
    after: &str,
) -> Option<usize> {
    let value = tag
        .split_once('=')
        .map(|(_, v)| v.trim().trim_matches(['"', '\'']).to_string());
    // Tags whose content is taken as is.
    let raw = |end: &str| -> (String, usize) {
        let lower = after.to_ascii_lowercase();
        match lower.find(end) {
            Some(i) => (after[..i].to_string(), i + end.len()),
            None => (after.to_string(), after.len()),
        }
    };
    if closing {
        match name {
            "b" | "i" | "u" | "s" | "strike" | "url" | "dynamiclink" | "color" | "spoiler"
            | "quote" | "callout" | "expand" | "carousel" | "list" | "olist" | "h1" | "h2"
            | "h3" | "th" => {
                if matches!(name, "h1" | "h2" | "h3") {
                    p.close(name);
                    p.flush();
                } else {
                    p.close(name);
                }
            }
            "p" => {
                if !p.in_list() {
                    p.flush();
                }
            }
            "tr" => p.line(),
            "td" | "table" | "previewimg" | "previewyoutube" | "img" | "video" | "code"
            | "noparse" | "hr" | "*" => {
                if name == "table" {
                    p.line();
                }
            }
            _ => return None,
        }
        return Some(0);
    }
    match name {
        "b" | "i" | "u" | "s" | "strike" | "spoiler" | "h1" | "h2" | "h3" | "th" => {
            if matches!(name, "h1" | "h2" | "h3") {
                p.flush();
            }
            p.opened(name, Kind::Inline);
            match name {
                "b" | "th" => p.style.bold = true,
                "i" => p.style.italic = true,
                "u" => p.style.underline = true,
                "s" | "strike" => p.style.strike = true,
                "spoiler" => p.style.spoiler = true,
                h => p.style.heading = h[1..].parse().unwrap_or(1),
            }
        }
        "color" => {
            p.opened(name, Kind::Inline);
            p.style.color = value.as_deref().and_then(parse_color).or(p.style.color);
        }
        "url" => {
            let url_val = tag.split_once('=').and_then(|(_, v)| {
                let v = v.trim_start();
                let s = match v.chars().next() {
                    Some(q @ ('"' | '\'')) => {
                        let rest = &v[1..];
                        &rest[..rest.find(q).unwrap_or(rest.len())]
                    }
                    _ => v.split_whitespace().next().unwrap_or(""),
                };
                (!s.is_empty()).then(|| s.to_string())
            });
            if attr(tag, "style").is_some_and(|s| s.eq_ignore_ascii_case("button"))
                && let Some(v) = url_val.as_deref()
            {
                let url = unwrap_link(v);
                if crate::links::validate_http_url(&url).is_some() {
                    let (inner, used) = raw("[/url]");
                    let label = decode(strip_tags(&inner).trim());
                    let label = if label.is_empty() { url.clone() } else { label };
                    p.push_block(Block::Button { label, url });
                    return Some(used);
                }
            }
            match url_val {
                Some(v) => {
                    let i = p.link(&v);
                    p.opened(name, Kind::Inline);
                    p.style.link = Some(i);
                }
                None => {
                    let i = p.link("");
                    p.opened(name, Kind::BareUrl(i));
                    p.style.link = Some(i);
                }
            }
        }
        "dynamiclink" => {
            if let Some(href) =
                attr(tag, "href").filter(|h| crate::links::validate_http_url(h).is_some())
            {
                if let Some(app_id) = store_app_id(&href) {
                    let (_, used) = raw("[/dynamiclink]");
                    p.push_block(Block::AppCard {
                        app_id,
                        url: unwrap_link(&href),
                    });
                    return Some(used);
                }
                p.opened(name, Kind::Inline);
                let i = p.link(&href);
                p.style.link = Some(i);
                if after
                    .trim_start()
                    .to_ascii_lowercase()
                    .starts_with("[/dynamiclink]")
                {
                    p.text(&href);
                }
            } else {
                p.opened(name, Kind::Inline);
            }
        }
        "img" => {
            if let Some(src) = attr(tag, "src") {
                let src = src.trim().to_string();
                if crate::links::validate_http_url(&src).is_some() {
                    p.push_block(Block::Image(src));
                }
                return Some(0);
            }
            let (url, used) = raw("[/img]");
            let url = url.trim().to_string();
            if crate::links::validate_http_url(&url).is_some() {
                p.push_block(Block::Image(url));
            }
            return Some(used);
        }
        "video" => {
            if let Some(poster) =
                attr(tag, "poster").filter(|u| crate::links::validate_http_url(u).is_some())
            {
                p.push_block(Block::Image(poster));
            }
        }
        "p" => {
            if p.in_list() {
                if !p.after_bullet {
                    p.line();
                }
            } else {
                p.flush();
            }
        }
        "carousel" => {
            p.flush();
            p.frames.push(Vec::new());
            p.opened(name, Kind::Carousel);
        }
        "expand" => {
            p.flush();
            p.frames.push(Vec::new());
            let title = attr(tag, "title")
                .map(|t| decode(t.trim()))
                .unwrap_or_default();
            p.opened(name, Kind::Expand(title));
        }
        "previewyoutube" => {
            let id = value
                .unwrap_or_default()
                .split(';')
                .next()
                .unwrap_or_default()
                .to_string();
            if let Some(id) = crate::links::valid_youtube_id(&id) {
                p.push_block(Block::Video(id.to_string()));
            }
        }
        // Inline pictures by preview id: the item's pictures show above instead.
        "previewimg" => {
            let (_, used) = raw("[/previewimg]");
            return Some(used);
        }
        "code" => {
            let (code, used) = raw("[/code]");
            p.push_block(Block::Code(decode(code.trim_matches('\n'))));
            return Some(used);
        }
        "noparse" => {
            let (text, used) = raw("[/noparse]");
            p.text(&text);
            return Some(used);
        }
        "quote" | "callout" => {
            p.flush();
            p.frames.push(Vec::new());
            p.opened(name, Kind::Quote);
            if name == "quote"
                && let Some(author) = value
                    .as_deref()
                    .map(|v| v.split(';').next().unwrap_or(v).trim())
                    .filter(|a| !a.is_empty())
            {
                let prev = p.style;
                p.style = Style {
                    italic: true,
                    dim: true,
                    ..Style::default()
                };
                p.text_raw(&i18n::t!("Originally posted by {name}:", name = author));
                p.newline();
                p.style = prev;
            }
        }
        "list" | "olist" => {
            p.flush();
            p.opened(
                name,
                Kind::List {
                    ordered: name == "olist",
                    n: 0,
                },
            );
        }
        "*" => p.list_item(),
        "hr" => p.push_block(Block::Hr),
        "table" => {
            let (body, used) = raw("[/table]");
            let rows = parse_bbcode_table(&body);
            if !rows.is_empty() {
                p.push_block(Block::Table(rows));
            }
            return Some(used);
        }
        "tr" => p.line(),
        "td" => {
            if p.para.last().is_some_and(|s| !s.text.ends_with('\n')) {
                p.text_raw("   ·   ");
            }
        }
        "br" => p.newline(),
        _ => return None,
    }
    Some(0)
}

/// Handles one HTML tag; returns how much of `after` it used.
fn handle_html(p: &mut Parser, name: &str, tag: &str, closing: bool, after: &str) -> usize {
    let class = attr(tag, "class").unwrap_or_default();
    let has = |c: &str| class.split_whitespace().any(|x| x == c);
    if closing {
        match name {
            "div" | "span" | "blockquote" | "a" | "b" | "strong" | "i" | "em" | "u" | "s"
            | "strike" | "del" | "font" | "ul" | "ol" | "h1" | "h2" | "h3" | "h4" | "th" => {
                let heading = p.style.heading > 0;
                p.close(name);
                if heading || matches!(name, "h1" | "h2" | "h3" | "h4") {
                    p.flush();
                } else if name == "div" {
                    p.line();
                }
            }
            "p" => {
                p.line();
                p.newline();
            }
            "tr" | "table" => p.line(),
            _ => {}
        }
        return 0;
    }
    match name {
        "br" => p.newline(),
        "p" => p.line(),
        "hr" => p.push_block(Block::Hr),
        "script" | "style" => {
            let end = format!("</{name}>");
            return after
                .to_ascii_lowercase()
                .find(&end)
                .map(|i| i + end.len())
                .unwrap_or(after.len());
        }
        "img" => {
            let src = attr(tag, "src").unwrap_or_default();
            if has("emoticon") || src.contains("/emoticon/") {
                // Small inline emoticons: their name as text.
                if let Some(alt) = attr(tag, "alt") {
                    p.text(&alt);
                }
            } else if crate::links::validate_http_url(&src).is_some() {
                p.push_block(Block::Image(src));
            }
        }
        "iframe" => {
            if let Some(id) = attr(tag, "src").as_deref().and_then(youtube_id) {
                p.push_block(Block::Video(id));
            }
            return after
                .to_ascii_lowercase()
                .find("</iframe>")
                .map(|i| i + 9)
                .unwrap_or(0);
        }
        "a" => {
            let href = attr(tag, "href").unwrap_or_default();
            // Steam wraps every picture in a link to itself; the picture is enough.
            let wraps_image = has("modalContentLink")
                || after.trim_start().to_ascii_lowercase().starts_with("<img");
            p.opened(name, Kind::Inline);
            if !href.is_empty() && !href.starts_with("javascript") && !wraps_image {
                let i = p.link(&href);
                p.style.link = Some(i);
            }
        }
        "b" | "strong" | "th" => {
            p.opened(name, Kind::Inline);
            p.style.bold = true;
        }
        "i" | "em" => {
            p.opened(name, Kind::Inline);
            p.style.italic = true;
        }
        "u" => {
            p.opened(name, Kind::Inline);
            p.style.underline = true;
        }
        "s" | "strike" | "del" => {
            p.opened(name, Kind::Inline);
            p.style.strike = true;
        }
        "font" => {
            p.opened(name, Kind::Inline);
            p.style.color = attr(tag, "color")
                .as_deref()
                .and_then(parse_color)
                .or(p.style.color);
        }
        "h1" | "h2" | "h3" | "h4" => {
            p.flush();
            p.opened(name, Kind::Inline);
            p.style.heading = name[1..].parse::<u8>().unwrap_or(1).min(3);
        }
        "blockquote" => {
            p.flush();
            p.frames.push(Vec::new());
            p.opened(name, Kind::Quote);
        }
        "ul" | "ol" => {
            p.flush();
            p.opened(
                name,
                Kind::List {
                    ordered: name == "ol",
                    n: 0,
                },
            );
        }
        "li" => p.list_item(),
        "tr" => p.line(),
        "td" => {
            if p.para.last().is_some_and(|s| !s.text.ends_with('\n')) {
                p.text_raw("   ·   ");
            }
        }
        "div" | "span" => {
            if has("bb_code") || has("codeblock") {
                // Code keeps its own lines.
                let end = after
                    .to_ascii_lowercase()
                    .find("</div>")
                    .unwrap_or(after.len());
                let code = after[..end].replace("<br>", "\n").replace("<br/>", "\n");
                p.push_block(Block::Code(client::hub::decode(&strip(&code))));
                return (end + 6).min(after.len());
            }
            if class.contains("YouTubeVideo") || class.contains("youtube") {
                if let Some(id) = attr(tag, "data-youtube")
                    .or_else(|| {
                        attr(tag, "id").map(|i| i.trim_start_matches("youtubeEmbed_").to_string())
                    })
                    .and_then(|i| crate::links::valid_youtube_id(&i).map(str::to_string))
                    .filter(|i| i.len() >= 6)
                {
                    p.push_block(Block::Video(id));
                }
            }
            if has("bb_blockquote") || has("quote") {
                p.flush();
                p.frames.push(Vec::new());
                p.opened(name, Kind::Quote);
                return 0;
            }
            if let Some(h) = ["bb_h1", "bb_h2", "bb_h3", "subSectionTitle"]
                .iter()
                .position(|c| has(c))
            {
                p.flush();
                p.opened(name, Kind::Inline);
                p.style.heading = (h as u8 + 1).min(3);
            } else {
                if name == "div" {
                    p.line();
                }
                p.opened(name, Kind::Inline);
            }
            if has("bb_spoiler") {
                p.style.spoiler = true;
            }
            if has("bb_quoteauthor") {
                p.style.italic = true;
                p.style.dim = true;
            }
            if has("bb_strike") {
                p.style.strike = true;
            }
            if let Some(c) = attr(tag, "style").and_then(|s| {
                s.split(';').find_map(|r| {
                    r.trim()
                        .strip_prefix("color:")
                        .map(|v| v.trim().to_string())
                })
            }) {
                p.style.color = parse_color(&c).or(p.style.color);
            }
            if has("bb_hr") {
                p.push_block(Block::Hr);
            }
        }
        _ => {}
    }
    0
}

fn strip(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out
}

fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut in_sq = false;
    let mut in_an = false;
    for c in s.chars() {
        match c {
            '[' if !in_an => in_sq = true,
            ']' if in_sq => in_sq = false,
            '<' if !in_sq => in_an = true,
            '>' if in_an => in_an = false,
            _ if !in_sq && !in_an => out.push(c),
            _ => {}
        }
    }
    out
}

fn store_app_id(url: &str) -> Option<u32> {
    let rest = url.split("store.steampowered.com/app/").nth(1)?;
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn parse_bbcode_table(body: &str) -> Vec<Vec<(String, bool)>> {
    let mut rows = Vec::new();
    let mut rest = body;
    while let Some(tr_start) = rest.to_ascii_lowercase().find("[tr]") {
        let after_tr = &rest[tr_start + 4..];
        let tr_end = after_tr
            .to_ascii_lowercase()
            .find("[/tr]")
            .unwrap_or(after_tr.len());
        let row_src = &after_tr[..tr_end];
        let mut cells = Vec::new();
        let mut cell_rest = row_src;
        while let Some((pos, is_header)) = [
            cell_rest
                .to_ascii_lowercase()
                .find("[th]")
                .map(|p| (p, true)),
            cell_rest
                .to_ascii_lowercase()
                .find("[td]")
                .map(|p| (p, false)),
        ]
        .into_iter()
        .flatten()
        .min_by_key(|(p, _)| *p)
        {
            let after_open = &cell_rest[pos + 4..];
            let close_tag = if is_header { "[/th]" } else { "[/td]" };
            let end = after_open
                .to_ascii_lowercase()
                .find(close_tag)
                .unwrap_or(after_open.len());
            let cell_text = decode(strip_tags(&after_open[..end]).trim());
            cells.push((cell_text, is_header));
            cell_rest = &after_open[(end + close_tag.len()).min(after_open.len())..];
        }
        if !cells.is_empty() {
            rows.push(cells);
        }
        rest = &after_tr[(tr_end + 5).min(after_tr.len())..];
    }
    rows
}

// ---------- layout ----------

fn job(
    t: &Theme,
    spans: &[Span],
    size: f32,
    color: Color32,
    width: f32,
    reveal: bool,
) -> (LayoutJob, Vec<Option<usize>>) {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let mut links = Vec::new();
    for s in spans {
        let st = s.style;
        let fs = match st.heading {
            1 => size * 1.7,
            2 => size * 1.38,
            3 => size * 1.15,
            _ => size,
        };
        let mut c = st.color.unwrap_or(if st.dim { t.text_dim } else { color });
        if st.link.is_some() {
            c = t.accent_text();
        }
        let font_id = if st.heading == 1 {
            w::font_bold(fs)
        } else if st.bold || st.heading > 1 {
            w::font_semibold(fs)
        } else {
            w::font(fs)
        };
        let mut f = TextFormat {
            font_id,
            color: c,
            italics: st.italic,
            line_height: Some(if st.heading > 0 { fs * 1.3 } else { fs * 1.45 }),
            ..Default::default()
        };
        if st.underline {
            f.underline = Stroke::new(1.0, c);
        }
        if st.strike {
            f.strikethrough = Stroke::new(1.0, c);
        }
        if st.spoiler && !reveal {
            f.color = t.text_faint.gamma_multiply(0.0);
            f.background = t.raised;
        } else if st.spoiler {
            f.background = t.raised;
        }
        job.append(&s.text, 0.0, f);
        links.push(st.link);
    }
    (job, links)
}

#[derive(Clone)]
struct OEmbedMeta {
    title: String,
    author: Option<String>,
}

enum OEmbedState {
    Pending,
    Ready(OEmbedMeta),
    Failed,
}

static YT_OEMBED: LazyLock<Mutex<HashMap<String, OEmbedState>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

static YT_HTTP: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .https_only(true)
        .connect_timeout(Duration::from_secs(5))
        .read_timeout(Duration::from_secs(8))
        .build()
        .unwrap_or_default()
});

static YT_RT: LazyLock<Option<tokio::runtime::Runtime>> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .ok()
});

fn youtube_oembed(ctx: &egui::Context, id: &str) -> Option<OEmbedMeta> {
    let mut map = YT_OEMBED.lock().unwrap();
    match map.get(id) {
        Some(OEmbedState::Ready(m)) => return Some(m.clone()),
        Some(OEmbedState::Pending | OEmbedState::Failed) => return None,
        None => {}
    }
    let Some(rt) = YT_RT.as_ref() else {
        map.insert(id.to_string(), OEmbedState::Failed);
        return None;
    };
    map.insert(id.to_string(), OEmbedState::Pending);
    let id_owned = id.to_string();
    let ctx = ctx.clone();
    rt.spawn(async move {
        let endpoint = format!("https://www.youtube.com/oembed?url=https://www.youtube.com/watch?v={id_owned}&format=json");
        let parsed = match YT_HTTP.get(&endpoint).send().await {
            Ok(resp) if resp.status().is_success() => resp.json::<serde_json::Value>().await.ok(),
            _ => None,
        };
        let state = parsed
            .and_then(|v| {
                let title = v.get("title").and_then(|t| t.as_str()).map(str::trim).filter(|s| !s.is_empty())?.to_string();
                let author = v.get("author_name").and_then(|a| a.as_str()).map(str::trim).filter(|s| !s.is_empty()).map(str::to_string);
                Some(OEmbedState::Ready(OEmbedMeta { title, author }))
            })
            .unwrap_or(OEmbedState::Failed);
        YT_OEMBED.lock().unwrap().insert(id_owned, state);
        ctx.request_repaint();
    });
    None
}

fn paint_elided_line(
    ui: &Ui,
    pos: egui::Pos2,
    max_w: f32,
    text: &str,
    font_id: egui::FontId,
    color: Color32,
    underline: bool,
) -> f32 {
    let mut fmt = TextFormat {
        font_id,
        color,
        ..Default::default()
    };
    if underline {
        fmt.underline = Stroke::new(1.0, color);
    }
    let mut job = LayoutJob::single_section(text.to_string(), fmt);
    job.wrap = egui::text::TextWrapping::truncate_at_width(max_w.max(20.0));
    let galley = ui.painter().layout_job(job);
    let h = galley.size().y;
    ui.painter().galley(pos, galley, color);
    h
}

/// Draw a document. Returns a link the user clicked (to open natively when
/// it's a Steam page, in the browser otherwise) or a picture to enlarge.
pub fn show(ui: &mut Ui, t: &Theme, doc: &Doc, size: f32) -> Option<Click> {
    let mut clicked = None;
    show_blocks(ui, t, &doc.blocks, &doc.links, size, &mut clicked, 0, false);
    clicked
}

/// Draw a Steam news document, rendering embedded videos as compact links.
pub fn show_news(ui: &mut Ui, t: &Theme, doc: &Doc, size: f32) -> Option<Click> {
    let mut clicked = None;
    show_blocks(ui, t, &doc.blocks, &doc.links, size, &mut clicked, 0, true);
    clicked
}

fn is_heading_block(b: &Block) -> bool {
    matches!(b, Block::Para(spans) if !spans.is_empty() && spans.iter().all(|s| s.style.heading > 0 || s.text.trim().is_empty()))
}

fn show_blocks(
    ui: &mut Ui,
    t: &Theme,
    blocks: &[Block],
    links: &[String],
    size: f32,
    clicked: &mut Option<Click>,
    depth: usize,
    compact_videos: bool,
) {
    for (i, b) in blocks.iter().enumerate() {
        if i > 0 {
            let space = if is_heading_block(b) {
                size * 1.1
            } else if is_heading_block(&blocks[i - 1]) {
                size * 0.35
            } else {
                size * 0.65
            };
            ui.add_space(space);
        }
        match b {
            Block::Para(spans) => {
                let width = ui.available_width();
                let id = ui.next_auto_id();
                let reveal = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
                let (job, link_of) = job(t, spans, size, t.text, width, reveal);
                let has_link = spans.iter().any(|s| s.style.link.is_some());
                let has_spoiler = spans.iter().any(|s| s.style.spoiler);
                if !has_link && !has_spoiler {
                    ui.set_width(width);
                    ui.add(egui::Label::new(job).selectable(true));
                    continue;
                }
                let sections: Vec<std::ops::Range<usize>> = job
                    .sections
                    .iter()
                    .map(|s| s.byte_range.start.0..s.byte_range.end.0)
                    .collect();
                let text = job.text.clone();
                let galley = ui.painter().layout_job(job);
                let (rect, resp) =
                    ui.allocate_exact_size(vec2(width, galley.size().y), Sense::click());
                // Which link (if any) is under the pointer.
                let hovered_link = resp.hover_pos().and_then(|pos| {
                    let c = galley.cursor_from_pos(pos - rect.min);
                    let byte = text.char_indices().nth(c.index.0).map(|(b, _)| b)?;
                    let s = sections.iter().position(|r| r.contains(&byte))?;
                    link_of.get(s).copied().flatten()
                });
                ui.painter().galley(rect.min, galley, t.text);
                resp.context_menu(|ui| {
                    if ui.button(i18n::t!("Copy")).clicked() {
                        ui.ctx().copy_text(text.clone());
                        ui.close();
                    }
                });
                if let Some(l) = hovered_link {
                    let url = links.get(l).cloned().unwrap_or_default();
                    let resp = resp
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(&url);
                    if resp.clicked() && !url.is_empty() {
                        *clicked = Some(Click::Link(url));
                    }
                } else if has_spoiler && resp.clicked() {
                    ui.ctx().data_mut(|d| d.insert_temp(id, !reveal));
                } else if has_spoiler {
                    resp.on_hover_text(i18n::t!("Spoiler: click to show"));
                }
            }
            Block::Image(url) => {
                let max = ui.available_width().min(900.0);
                let sized =
                    crate::sized_images::inline_url(url, max, 700.0, ui.ctx().pixels_per_point());
                let r = w::picture_fit_width(ui, t, &sized, max, 700.0, 24.0);
                if r.on_hover_cursor(egui::CursorIcon::ZoomIn).clicked() {
                    *clicked = Some(Click::Image(url.clone()));
                }
            }
            Block::Video(id) => {
                let Some(id) = crate::links::valid_youtube_id(id) else {
                    continue;
                };
                let url = format!("https://www.youtube.com/watch?v={id}");
                if compact_videos {
                    let resp = ui.add(
                        egui::Button::new(
                            egui::RichText::new(i18n::t!("Watch on YouTube"))
                                .size(size)
                                .color(t.accent_text()),
                        )
                        .frame(false),
                    );
                    if resp.hovered() {
                        let y = resp.rect.bottom() - 2.0;
                        ui.painter().hline(
                            resp.rect.x_range(),
                            y,
                            Stroke::new(1.0, t.accent_text()),
                        );
                    }
                    if resp
                        .on_hover_text(&url)
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        *clicked = Some(Click::Link(url));
                    }
                } else {
                    let wdt = ui.available_width().min(640.0);
                    let (rect, resp) =
                        ui.allocate_exact_size(vec2(wdt, wdt * 9.0 / 16.0), Sense::click());
                    w::image_or_skeleton(
                        ui,
                        t,
                        rect,
                        &format!("https://img.youtube.com/vi/{id}/hqdefault.jpg"),
                        CornerRadius::same(4),
                    );
                    let hover = resp.hovered();
                    ui.painter().circle_filled(
                        rect.center(),
                        30.0,
                        if hover {
                            t.accent
                        } else {
                            Color32::from_black_alpha(170)
                        },
                    );
                    ui.painter().text(
                        rect.center(),
                        egui::Align2::CENTER_CENTER,
                        icons::PLAY,
                        w::font(26.0),
                        Color32::WHITE,
                    );
                    if resp
                        .on_hover_text(i18n::t!("Watch on YouTube"))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        *clicked = Some(Click::Link(url));
                    }
                }
            }
            Block::YoutubeCard { id, url } => {
                let Some(id) = crate::links::valid_youtube_id(id) else {
                    continue;
                };
                let meta = youtube_oembed(ui.ctx(), id);
                let (card, resp) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 92.0), Sense::click());
                let hover = ui
                    .ctx()
                    .animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                ui.painter().rect_filled(
                    card,
                    t.corner_small(),
                    w::mix(t.surface, t.surface_hover, hover),
                );
                if t.widget_style != ui::WidgetStyle::Adwaita {
                    ui.painter().rect_stroke(
                        card,
                        t.corner_small(),
                        Stroke::new(1.0, t.border),
                        egui::StrokeKind::Inside,
                    );
                }
                let thumb = egui::Rect::from_min_size(
                    egui::pos2(card.left() + 10.0, card.center().y - 36.0),
                    vec2(128.0, 72.0),
                );
                w::image_or_skeleton(
                    ui,
                    t,
                    thumb,
                    &format!("https://img.youtube.com/vi/{id}/mqdefault.jpg"),
                    CornerRadius::same(4),
                );
                ui.painter().circle_filled(
                    thumb.center(),
                    15.0,
                    if resp.hovered() {
                        t.accent
                    } else {
                        Color32::from_black_alpha(170)
                    },
                );
                ui.painter().text(
                    thumb.center(),
                    Align2::CENTER_CENTER,
                    icons::PLAY,
                    w::font(14.0),
                    Color32::WHITE,
                );

                let tx = thumb.right() + 14.0;
                let tw = (card.right() - 12.0 - tx).max(40.0);
                let title = meta
                    .as_ref()
                    .map(|m| format!("YouTube: {}", m.title))
                    .unwrap_or_else(|| i18n::t!("Watch on YouTube").to_string());
                let mut y = card.top()
                    + if meta.as_ref().and_then(|m| m.author.as_ref()).is_some() {
                        15.0
                    } else {
                        24.0
                    };
                y += paint_elided_line(
                    ui,
                    egui::pos2(tx, y),
                    tw,
                    &title,
                    w::font_semibold(size),
                    t.accent_text(),
                    resp.hovered(),
                ) + 4.0;
                if let Some(author) = meta.as_ref().and_then(|m| m.author.as_deref()) {
                    y += paint_elided_line(
                        ui,
                        egui::pos2(tx, y),
                        tw,
                        author,
                        w::font(size * 0.88),
                        t.text_dim,
                        false,
                    ) + 3.0;
                }
                paint_elided_line(
                    ui,
                    egui::pos2(tx, y),
                    tw,
                    url,
                    w::font(size * 0.85),
                    t.text_faint,
                    false,
                );
                if resp
                    .on_hover_text(url)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    *clicked = Some(Click::Link(url.clone()));
                }
            }
            Block::Button { label, url } => {
                if w::button(ui, t, None, label, w::Kind::Primary, w::Size::Md)
                    .on_hover_text(url)
                    .clicked()
                {
                    *clicked = Some(Click::Link(url.clone()));
                }
            }
            Block::Expand { title, blocks } => {
                let heading = if title.is_empty() {
                    "..."
                } else {
                    title.as_str()
                };
                egui::Frame::new()
                    .fill(t.surface)
                    .corner_radius(t.corner_small())
                    .inner_margin(egui::Margin::symmetric(12, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::CollapsingHeader::new(w::text_semibold(heading, size, t.text))
                            .id_salt(("rich-expand", depth, i, heading))
                            .default_open(false)
                            .show(ui, |ui| {
                                if depth < 6 {
                                    show_blocks(
                                        ui,
                                        t,
                                        blocks,
                                        links,
                                        size,
                                        clicked,
                                        depth + 1,
                                        compact_videos,
                                    );
                                }
                            });
                    });
            }
            Block::Carousel(urls) if !urls.is_empty() => {
                let id = ui.next_auto_id();
                let mut idx = ui
                    .ctx()
                    .data(|d| d.get_temp::<usize>(id))
                    .unwrap_or(0)
                    .min(urls.len() - 1);
                let url = &urls[idx];
                let max = ui.available_width().min(900.0);
                let sized =
                    crate::sized_images::inline_url(url, max, 700.0, ui.ctx().pixels_per_point());
                let r = w::picture_fit_width(ui, t, &sized, max, 700.0, 24.0);
                if r.on_hover_cursor(egui::CursorIcon::ZoomIn).clicked() {
                    *clicked = Some(Click::Image(url.clone()));
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if w::button(
                        ui,
                        t,
                        Some(icons::CARET_LEFT),
                        "",
                        w::Kind::Ghost,
                        w::Size::Sm,
                    )
                    .clicked()
                    {
                        idx = if idx == 0 { urls.len() - 1 } else { idx - 1 };
                    }
                    ui.label(w::text(
                        format!("{} / {}", idx + 1, urls.len()),
                        12.5,
                        t.text_dim,
                    ));
                    if w::button(
                        ui,
                        t,
                        Some(icons::CARET_RIGHT),
                        "",
                        w::Kind::Ghost,
                        w::Size::Sm,
                    )
                    .clicked()
                    {
                        idx = (idx + 1) % urls.len();
                    }
                });
                ui.ctx().data_mut(|d| d.insert_temp(id, idx));
            }
            Block::Carousel(_) => {}
            Block::Table(rows) => {
                egui::Frame::new()
                    .fill(t.surface)
                    .corner_radius(t.corner_small())
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        egui::Grid::new(("rich-table", depth, i))
                            .striped(true)
                            .spacing([16.0, 6.0])
                            .show(ui, |ui| {
                                for row in rows {
                                    for (cell, is_header) in row {
                                        let rt = if *is_header {
                                            w::text_semibold(cell, size * 0.95, t.text)
                                        } else {
                                            w::text(cell, size * 0.95, t.text_dim)
                                        };
                                        ui.add(egui::Label::new(rt).wrap());
                                    }
                                    ui.end_row();
                                }
                            });
                    });
            }
            Block::AppCard { app_id, url } => {
                let (card, resp) = ui.allocate_exact_size(
                    vec2(ui.available_width().min(520.0), 76.0),
                    Sense::click(),
                );
                let hover = ui
                    .ctx()
                    .animate_bool_with_time(resp.id, resp.hovered(), 0.1);
                ui.painter().rect_filled(
                    card,
                    t.corner_small(),
                    w::mix(t.surface, t.surface_hover, hover),
                );
                if t.widget_style != ui::WidgetStyle::Adwaita {
                    ui.painter().rect_stroke(
                        card,
                        t.corner_small(),
                        Stroke::new(1.0, t.border),
                        egui::StrokeKind::Inside,
                    );
                }
                let thumb = egui::Rect::from_min_size(
                    egui::pos2(card.left() + 10.0, card.center().y - 28.0),
                    vec2(150.0, 56.0),
                );
                let capsule = format!(
                    "https://shared.fastly.steamstatic.com/store_item_assets/steam/apps/{app_id}/capsule_231x87.jpg"
                );
                w::image_or_skeleton(ui, t, thumb, &capsule, CornerRadius::same(4));
                let tx = thumb.right() + 14.0;
                let tw = (card.right() - 12.0 - tx).max(40.0);
                paint_elided_line(
                    ui,
                    egui::pos2(tx, card.top() + 16.0),
                    tw,
                    &i18n::t!("Store"),
                    w::font_semibold(size),
                    t.accent_text(),
                    resp.hovered(),
                );
                paint_elided_line(
                    ui,
                    egui::pos2(tx, card.top() + 38.0),
                    tw,
                    url,
                    w::font(size * 0.85),
                    t.text_faint,
                    false,
                );
                if resp
                    .on_hover_text(url)
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    *clicked = Some(Click::Link(url.clone()));
                }
            }
            Block::Quote(inner) => {
                egui::Frame::new()
                    .fill(t.raised.gamma_multiply(0.7))
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(egui::Margin {
                        left: 14,
                        right: 10,
                        top: 8,
                        bottom: 8,
                    })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let top = ui.min_rect().top();
                        if depth < 6 {
                            show_blocks(
                                ui,
                                t,
                                inner,
                                links,
                                size * 0.95,
                                clicked,
                                depth + 1,
                                compact_videos,
                            );
                        }
                        let left = ui.min_rect().left() - 10.0;
                        ui.painter().vline(
                            left,
                            top..=ui.min_rect().bottom(),
                            Stroke::new(3.0, t.border),
                        );
                    });
            }
            Block::Code(code) => {
                egui::Frame::new()
                    .fill(t.raised)
                    .corner_radius(CornerRadius::same(4))
                    .inner_margin(egui::Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(code)
                                    .monospace()
                                    .size(size * 0.9)
                                    .color(t.text),
                            )
                            .wrap(),
                        );
                    });
            }
            Block::Hr => {
                let (r, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::hover());
                ui.painter()
                    .hline(r.x_range(), r.center().y, Stroke::new(1.0, t.border));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(doc: &Doc) -> String {
        doc.blocks
            .iter()
            .map(|b| match b {
                Block::Para(s) => s.iter().map(|s| s.text.as_str()).collect::<String>(),
                Block::Image(u) => format!("[img {u}]"),
                Block::Video(v) => format!("[video {v}]"),
                Block::YoutubeCard { id, .. } => format!("[yt-card {id}]"),
                Block::Button { label, url } => format!("[btn {label} -> {url}]"),
                Block::Expand { title, blocks } => format!(
                    "[expand {title}: {}]",
                    text(&Doc {
                        blocks: blocks.clone(),
                        links: vec![]
                    })
                ),
                Block::Carousel(urls) => format!("[carousel {}]", urls.join(",")),
                Block::Table(rows) => format!("[table {} rows]", rows.len()),
                Block::AppCard { app_id, .. } => format!("[app {app_id}]"),
                Block::Quote(q) => format!(
                    "[quote {}]",
                    text(&Doc {
                        blocks: q.clone(),
                        links: vec![]
                    })
                ),
                Block::Code(c) => format!("[code {c}]"),
                Block::Hr => "[hr]".into(),
            })
            .collect::<Vec<_>>()
            .join(" | ")
    }

    #[test]
    fn bbcode() {
        let d = parse(
            "[h1]Install[/h1]Put it in [b]Mods[/b].\n[img]https://i/1.png[/img]\n[list][*]one[*]two[/list][url=https://example.com]site[/url] [url]https://x.y[/url]\n[quote=Ferris;123]hi[/quote][previewyoutube=abcdefgh;full][/previewyoutube]",
        );
        assert_eq!(
            text(&d),
            "Install | Put it in Mods. | [img https://i/1.png] | •  one\n•  two | site https://x.y | [quote Originally posted by Ferris:\nhi] | [video abcdefgh]"
        );
        assert_eq!(
            d.links,
            vec!["https://example.com".to_string(), "https://x.y".to_string()]
        );
        let Block::Para(s) = &d.blocks[0] else {
            panic!()
        };
        assert_eq!(s[0].style.heading, 1);
        assert!(
            matches!(&d.blocks[1], Block::Para(s) if s.iter().any(|s| s.text == "Mods" && s.style.bold))
        );
        // Brackets that aren't tags stay.
        assert_eq!(text(&parse("[x] and [y]")), "[x] and [y]");
    }

    #[test]
    fn html() {
        let d = parse(
            r#"Hello <b>there</b><br>Line two<div class="bb_h1">Title</div><blockquote class="bb_blockquote"><div class="bb_quoteauthor">Originally posted by <b>A</b>:</div>quoted</blockquote>after <a href="https://steamcommunity.com/linkfilter/?u=https%3A%2F%2Fwiki.example%2Fa" class="bb_link">wiki</a><a href="https://img/full.png" class="modalContentLink"><img src="https://img/full.png" class="sharedFilePreviewImage"></a><ul class="bb_ul"><li>a</li><li>b</li></ul><span class="bb_spoiler"><span>secret</span></span>"#,
        );
        assert_eq!(
            text(&d),
            "Hello there\nLine two | Title | [quote Originally posted by A:\nquoted] | after wiki | [img https://img/full.png] | •  a\n•  b | secret"
        );
        assert_eq!(d.links, vec!["https://wiki.example/a".to_string()]);
        let Block::Para(s) = d.blocks.last().unwrap() else {
            panic!()
        };
        assert!(s.iter().any(|s| s.text == "secret" && s.style.spoiler));
    }

    #[test]
    fn headings_flush_and_bare_urls_autolink() {
        let d = parse("[h2]Title[/h2]\n\n\nBody with https://youtu.be/wIG2w6i3QAs.");
        assert_eq!(d.blocks.len(), 2);
        let Block::Para(h) = &d.blocks[0] else {
            panic!()
        };
        assert_eq!(h.len(), 1);
        assert_eq!(h[0].text, "Title");
        assert_eq!(h[0].style.heading, 2);

        let Block::Para(body) = &d.blocks[1] else {
            panic!()
        };
        assert!(
            body.iter()
                .any(|s| s.text == "https://youtu.be/wIG2w6i3QAs" && s.style.link == Some(0))
        );
        assert_eq!(d.links, vec!["https://youtu.be/wIG2w6i3QAs".to_string()]);
    }

    #[test]
    fn standalone_youtube_url_becomes_card() {
        let d = parse("[h2]Clip[/h2]\n\nhttps://youtu.be/wIG2w6i3QAs\n\nAfter");
        assert_eq!(text(&d), "Clip | [yt-card wIG2w6i3QAs] | After");

        let d2 = parse("[p][url]https://www.youtube.com/watch?v=wIG2w6i3QAs[/url][/p]");
        assert_eq!(text(&d2), "[yt-card wIG2w6i3QAs]");
    }

    #[test]
    fn code_and_entities() {
        let d = parse("[code]let x = 1;\nlet y = &amp;x;[/code]Tom&#39;s");
        assert_eq!(text(&d), "[code let x = 1;\nlet y = &x;] | Tom's");
    }

    #[test]
    fn rejects_unsafe_image_and_video_tags() {
        let d = parse(
            "[img]file://attacker/share/a.png[/img][img]http:file://attacker/share/a.png[/img][previewyoutube=abc&list=evil][/previewyoutube][url=image:file://attacker/share/a.png]click[/url]",
        );
        assert_eq!(text(&d), "click");
        assert_eq!(
            d.links,
            vec!["image:file://attacker/share/a.png".to_string()]
        );

        let html_doc = parse(
            r#"<img src="file://attacker/share/a.png"><img src="https://ok.example/a.png"><div class="YouTubeVideo" data-youtube="bad&list=evil"></div>"#,
        );
        assert_eq!(text(&html_doc), "[img https://ok.example/a.png]");
    }

    #[test]
    fn steam_partner_event_bbcode_tags() {
        let d = parse(
            r#"[p]First para.[/p][list][*][p]One[/p][/*][*][p]Two[/p][/*][/list][img src="https://i/a.gif"][/img][url="https://example.com" style="button"]Go[/url][dynamiclink href="https://store.steampowered.com/app/10"][/dynamiclink][carousel][img src="https://i/c1.png"][/img][img src="https://i/c2.png"][/img][/carousel][expand title="Notes"][p]Inside[/p][/expand][callout]Note[/callout][video poster="https://i/p.jpg"][/video][table][tr][th]Col[/th][/tr][tr][td]Val[/td][/tr][/table]"#,
        );
        assert_eq!(
            text(&d),
            "First para. | •  One\n•  Two | [img https://i/a.gif] | [btn Go -> https://example.com] | [app 10] | [carousel https://i/c1.png,https://i/c2.png] | [expand Notes: Inside] | [quote Note] | [img https://i/p.jpg] | [table 2 rows]"
        );
        assert!(d.links.is_empty());
    }
}

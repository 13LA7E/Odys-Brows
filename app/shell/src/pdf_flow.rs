//! From the pieces of a PDF to a document one can edit (Q-21).
//!
//! A PDF has no paragraphs: it says "these letters at this place". LibreOffice reads that and hands
//! over every line with its position and typeface (as a flat drawing, `.fodg`); its own PDF to Word
//! conversion then leaves one box per line, which nobody can edit. This module puts the lines
//! together again: columns, paragraphs, headings, lists, tables and pictures, written as a flat
//! text document (`.fodt`) that LibreOffice saves as Word.
//!
//! It works from what is seen (gaps, edges, sizes), so it is a good guess, never a certainty.
//! All lengths are in centimetres.

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;

// ---- a small XML reader: LibreOffice's own output, always well formed ------------------------

enum Xml<'a> {
    /// Name, attributes, and whether it is empty (`<a/>`).
    Start(&'a str, &'a str, bool),
    End(&'a str),
    Text(&'a str),
}

fn read(xml: &str) -> impl Iterator<Item = Xml<'_>> {
    let mut rest = xml;
    std::iter::from_fn(move || {
        loop {
            if rest.is_empty() {
                return None;
            }
            let Some(tag) = rest.strip_prefix('<') else {
                let end = rest.find('<').unwrap_or(rest.len());
                let (text, after) = rest.split_at(end);
                rest = after;
                return Some(Xml::Text(text));
            };
            let end = tag.find('>').unwrap_or(tag.len());
            let inside = &tag[..end];
            rest = tag.get(end + 1..).unwrap_or("");
            if inside.starts_with(['?', '!']) {
                continue;
            }
            if let Some(name) = inside.strip_prefix('/') {
                return Some(Xml::End(name.trim()));
            }
            let empty = inside.ends_with('/');
            let inside = inside.trim_end_matches('/');
            let (name, attrs) = inside
                .split_once(char::is_whitespace)
                .unwrap_or((inside, ""));
            return Some(Xml::Start(name, attrs, empty));
        }
    })
}

fn attr<'a>(attrs: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(at) = attrs[from..].find(name) {
        let at = from + at;
        let starts = at == 0 || attrs[..at].ends_with(char::is_whitespace);
        if starts && let Some(value) = attrs[at + name.len()..].strip_prefix("=\"") {
            return value.split('"').next();
        }
        from = at + name.len();
    }
    None
}

fn plain(text: &str) -> String {
    if !text.contains('&') {
        return text.to_string();
    }
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest.find(';') else { break };
        let name = &rest[1..end];
        let sign = match name {
            "lt" => Some('<'),
            "gt" => Some('>'),
            "amp" => Some('&'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => name
                .strip_prefix("#x")
                .map_or_else(
                    || name.strip_prefix('#').and_then(|n| n.parse().ok()),
                    |h| u32::from_str_radix(h, 16).ok(),
                )
                .and_then(char::from_u32),
        };
        out.extend(sign);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    out
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

/// `1.2cm`, `3mm`, `0.5in`, `12pt` in centimetres.
fn cm(value: &str) -> Option<f32> {
    let at = value.find(|c: char| c.is_ascii_alphabetic())?;
    let n: f32 = value[..at].trim().parse().ok()?;
    let one = match &value[at..] {
        "cm" => 1.0,
        "mm" => 0.1,
        "in" => 2.54,
        "pt" => 2.54 / 72.0,
        _ => return None,
    };
    n.is_finite().then_some(n * one)
}

// ---- what is on a page ------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Default)]
struct Look {
    size: f32,
    bold: bool,
    italic: bool,
    raised: bool,
    color: String,
    font: String,
}

#[derive(Clone, Debug, PartialEq)]
struct Run {
    text: String,
    look: usize,
}

/// Some text in one line.
#[derive(Clone, Debug)]
struct Piece {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    runs: Vec<Run>,
}

impl Piece {
    fn right(&self) -> f32 {
        self.x + self.w
    }
    fn middle(&self) -> f32 {
        self.y + self.h / 2.0
    }
    fn text(&self) -> String {
        self.runs.iter().map(|r| r.text.as_str()).collect()
    }
    fn chars(&self) -> usize {
        self.runs.iter().map(|r| r.text.chars().count()).sum()
    }
    /// The look of most of its letters.
    fn look(&self) -> usize {
        let mut n: HashMap<usize, usize> = HashMap::new();
        for r in &self.runs {
            *n.entry(r.look).or_default() += r.text.chars().count();
        }
        n.into_iter()
            .max_by_key(|&(l, n)| (n, l))
            .map_or(0, |e| e.0)
    }
    fn trim(&mut self) {
        while let Some(first) = self.runs.first_mut() {
            first.text = first.text.trim_start().to_string();
            if !first.text.is_empty() {
                break;
            }
            self.runs.remove(0);
        }
        while let Some(last) = self.runs.last_mut() {
            last.text = last.text.trim_end().to_string();
            if !last.text.is_empty() {
                break;
            }
            self.runs.pop();
        }
    }
}

#[derive(Clone, Debug)]
struct Picture {
    y: f32,
    w: f32,
    h: f32,
    data: String,
}

#[derive(Default, Debug)]
struct Page {
    w: f32,
    h: f32,
    pieces: Vec<Piece>,
    pictures: Vec<Picture>,
    /// Text that doesn't run across: up the side, or in a chart.
    turned: Vec<Piece>,
    /// Drawn shapes that are neither ruled lines nor boxes: a chart has many.
    shapes: usize,
    /// Ruled lines: down (x, top, bottom) and across (y, left, right).
    down: Vec<(f32, f32, f32)>,
    across: Vec<(f32, f32, f32)>,
}

#[derive(Default)]
struct Drawing {
    looks: Vec<Look>,
    pages: Vec<Page>,
}

/// A line this thin is a ruled line, not a box.
const THIN: f32 = 0.07;

fn position(attrs: &str) -> Option<(f32, f32)> {
    if let (Some(x), Some(y)) = (attr(attrs, "svg:x"), attr(attrs, "svg:y")) {
        return Some((cm(x)?, cm(y)?));
    }
    let moved = attr(attrs, "draw:transform")?.split("translate").nth(1)?;
    let mut n = moved
        .trim_matches(|c: char| c == '(' || c == ')' || c == ' ')
        .split_whitespace();
    Some((cm(n.next()?)?, cm(n.next()?.trim_end_matches(')'))?))
}

/// `rotate (1.57) translate (...)`: not lying as text usually does.
fn is_turned(transform: &str) -> bool {
    transform
        .split("rotate")
        .nth(1)
        .and_then(|t| t.trim_start_matches([' ', '(']).split([')', ' ']).next())
        .and_then(|n| n.parse::<f32>().ok())
        .is_some_and(|angle| angle.abs() > 0.1)
}

/// The names of typefaces inside PDFs are those of the program that made it (`ABCDEF+NimbusRomNo9L`).
/// Word needs one it has.
fn known_font(name: &str) -> String {
    let name = name.split_once('+').map_or(name, |n| n.1);
    let low = name.to_lowercase().replace([' ', '-'], "");
    let has = |parts: &[&str]| parts.iter().any(|p| low.contains(p));
    match () {
        () if has(&["nimbusmon", "courier", "cmtt", "sftt", "lmmono"]) => "Courier New".into(),
        () if has(&["nimbussan", "helvetica", "arial"]) => "Arial".into(),
        () if has(&["nimbusrom", "times", "sfrm", "lmroman"]) || low.starts_with("cm") => {
            "Times New Roman".into()
        }
        () => name.split('-').next().unwrap_or(name).to_string(),
    }
}

fn parse(xml: &str) -> Drawing {
    let mut out = Drawing {
        looks: vec![Look {
            size: 12.0,
            ..Look::default()
        }],
        ..Drawing::default()
    };
    let mut fonts: HashMap<String, String> = HashMap::new();
    let mut styles: HashMap<String, usize> = HashMap::new();
    let mut layouts: HashMap<String, (f32, f32)> = HashMap::new();
    let mut masters: HashMap<String, String> = HashMap::new();
    let (mut style, mut layout) = (String::new(), String::new());
    let mut frame: Option<Piece> = None;
    let mut turned = false;
    let mut span = 0usize;
    let mut picture: Option<String> = None;
    let mut in_text = false;
    let mut in_data = false;

    for event in read(xml) {
        match event {
            Xml::Start("style:font-face", a, _) => {
                if let (Some(n), Some(f)) = (attr(a, "style:name"), attr(a, "svg:font-family")) {
                    fonts.insert(n.to_string(), known_font(plain(f).trim_matches('\'')));
                }
            }
            Xml::Start("style:page-layout", a, _) => {
                layout = attr(a, "style:name").unwrap_or_default().to_string();
            }
            Xml::Start("style:page-layout-properties", a, _) => {
                if let (Some(w), Some(h)) = (
                    attr(a, "fo:page-width").and_then(cm),
                    attr(a, "fo:page-height").and_then(cm),
                ) {
                    layouts.insert(layout.clone(), (w, h));
                }
            }
            Xml::Start("style:master-page", a, _) => {
                if let (Some(n), Some(l)) =
                    (attr(a, "style:name"), attr(a, "style:page-layout-name"))
                {
                    masters.insert(n.to_string(), l.to_string());
                }
            }
            Xml::Start("style:style", a, _) => {
                style = match attr(a, "style:family") {
                    Some("text") => attr(a, "style:name").unwrap_or_default().to_string(),
                    _ => String::new(),
                };
            }
            Xml::Start("style:text-properties", a, _) if !style.is_empty() => {
                let size = attr(a, "fo:font-size").and_then(cm);
                let look = Look {
                    size: size.map_or(12.0, |s| (s * 72.0 / 2.54 * 2.0).round() / 2.0),
                    bold: attr(a, "fo:font-weight")
                        .is_some_and(|w| w == "bold" || w.parse::<u32>().is_ok_and(|w| w >= 600)),
                    italic: attr(a, "fo:font-style").is_some_and(|s| s != "normal"),
                    raised: attr(a, "style:text-position").is_some_and(|p| p.starts_with("super")),
                    color: attr(a, "fo:color").unwrap_or("#000000").to_string(),
                    font: attr(a, "style:font-name")
                        .and_then(|n| fonts.get(n).cloned())
                        .or_else(|| attr(a, "fo:font-family").map(|f| known_font(&plain(f))))
                        .unwrap_or_default(),
                };
                let at = out.looks.iter().position(|l| *l == look);
                let at = at.unwrap_or_else(|| {
                    out.looks.push(look);
                    out.looks.len() - 1
                });
                styles.insert(style.clone(), at);
            }
            Xml::Start("draw:page", a, _) => {
                let (w, h) = attr(a, "draw:master-page-name")
                    .and_then(|m| layouts.get(masters.get(m)?))
                    .copied()
                    .unwrap_or((21.0, 29.7));
                out.pages.push(Page {
                    w,
                    h,
                    ..Page::default()
                });
            }
            Xml::Start("draw:frame", a, _) => {
                turned = attr(a, "draw:transform").is_some_and(is_turned);
                if let Some((x, y)) = position(a) {
                    frame = Some(Piece {
                        x,
                        y,
                        w: attr(a, "svg:width").and_then(cm).unwrap_or(0.0),
                        h: attr(a, "svg:height").and_then(cm).unwrap_or(0.4),
                        runs: Vec::new(),
                    });
                }
                picture = None;
            }
            Xml::End("draw:frame") => {
                if let (Some(mut f), Some(page)) = (frame.take(), out.pages.last_mut()) {
                    if let Some(data) = picture.take().filter(|d| !d.is_empty()) {
                        page.pictures.push(Picture {
                            y: f.y,
                            w: f.w,
                            h: f.h,
                            data,
                        });
                    }
                    f.trim();
                    if !f.runs.is_empty() {
                        let to = if turned {
                            &mut page.turned
                        } else {
                            &mut page.pieces
                        };
                        to.push(f);
                    }
                }
            }
            Xml::Start("office:binary-data", _, false) => in_data = true,
            Xml::End("office:binary-data") => in_data = false,
            Xml::Start("text:p", _, empty) => {
                in_text = !empty;
                span = 0;
                // Two paragraphs in one frame are two lines of one text.
                if let Some(run) = frame.as_mut().and_then(|f| f.runs.last_mut()) {
                    run.text.push(' ');
                }
            }
            Xml::End("text:p") => in_text = false,
            Xml::Start("text:span", a, _) => {
                span = attr(a, "text:style-name")
                    .and_then(|n| styles.get(n).copied())
                    .unwrap_or(0);
            }
            Xml::End("text:span") => span = 0,
            Xml::Start("text:s" | "text:tab" | "text:line-break", ..) if in_text => {
                if let Some(f) = &mut frame {
                    f.runs.push(Run {
                        text: " ".into(),
                        look: span,
                    });
                }
            }
            Xml::Text(t) if in_data => {
                // A picture can be there twice (as SVG and as pixels): the first one counts.
                if picture.is_none() {
                    picture = Some(t.split_whitespace().collect());
                }
            }
            Xml::Text(t) if in_text => {
                if let Some(f) = &mut frame {
                    let text = plain(t).replace(['\n', '\r', '\t'], " ");
                    match f.runs.last_mut() {
                        Some(r) if r.look == span => r.text.push_str(&text),
                        _ => f.runs.push(Run { text, look: span }),
                    }
                }
            }
            Xml::Start("draw:line", a, _) => {
                let at = |n| attr(a, n).and_then(cm);
                if let (Some(x1), Some(y1), Some(x2), Some(y2), Some(page)) = (
                    at("svg:x1"),
                    at("svg:y1"),
                    at("svg:x2"),
                    at("svg:y2"),
                    out.pages.last_mut(),
                ) {
                    if (x1 - x2).abs() < THIN {
                        page.down.push((x1, y1.min(y2), y1.max(y2)));
                    } else if (y1 - y2).abs() < THIN {
                        page.across.push((y1, x1.min(x2), x1.max(x2)));
                    }
                }
            }
            Xml::Start("draw:path" | "draw:polygon" | "draw:polyline" | "draw:rect", a, _) => {
                if let (Some((x, y)), Some(w), Some(h), Some(page)) = (
                    position(a),
                    attr(a, "svg:width").and_then(cm),
                    attr(a, "svg:height").and_then(cm),
                    out.pages.last_mut(),
                ) {
                    if w < THIN && h > 0.3 {
                        page.down.push((x, y, y + h));
                    } else if h < THIN && w > 0.3 {
                        page.across.push((y, x, x + w));
                    } else {
                        page.shapes += 1;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

// ---- lines ------------------------------------------------------------------------------------

fn em(looks: &[Look], piece: &Piece) -> f32 {
    looks[piece.look()].size * 2.54 / 72.0
}

/// Two pieces that stand on one line.
fn beside(a: &Piece, b: &Piece) -> bool {
    let shared = (a.y + a.h).min(b.y + b.h) - a.y.max(b.y);
    shared > 0.5 * a.h.min(b.h)
}

/// Pieces next to each other become one, except over a wide gap or a ruled line.
fn join_lines(looks: &[Look], page: &mut Page) {
    let mut pieces = Vec::new();
    for p in std::mem::take(&mut page.pieces) {
        cut_at_rules(p, &page.down, &mut pieces);
    }
    pieces.sort_by(|a: &Piece, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap());
    let mut out: Vec<Piece> = Vec::new();
    // By the left edge within a line, so that what follows is found when it comes.
    pieces.sort_by(|a, b| a.x.total_cmp(&b.x));
    for p in pieces {
        let size = em(looks, &p);
        let ruled = |a: f32, b: f32| {
            page.down.iter().any(|&(x, y1, y2)| {
                x > a - 0.1 && x < b + 0.1 && y1 < p.middle() && y2 > p.middle()
            })
        };
        let before = out
            .iter_mut()
            .filter(|o| beside(o, &p) && o.x <= p.x && !is_bullet(&o.text()))
            .filter(|o| {
                let gap = p.x - o.right();
                gap > -0.5 * size && gap < 1.2 * size && !ruled(o.right(), p.x)
            })
            .max_by(|a, b| a.right().total_cmp(&b.right()));
        match before {
            Some(o) => {
                if p.x - o.right() > 0.12 * size
                    && let Some(last) = o.runs.last_mut()
                    && !last.text.ends_with(' ')
                {
                    last.text.push(' ');
                }
                let (top, bottom) = (o.y.min(p.y), (o.y + o.h).max(p.y + p.h));
                o.w = p.right().max(o.right()) - o.x;
                (o.y, o.h) = (top, bottom - top);
                o.runs.extend(p.runs);
            }
            None => out.push(p),
        }
    }
    out.sort_by(|a, b| a.y.total_cmp(&b.y));
    page.pieces = out;
}

/// A line of text that runs across a ruled line down is the text of two cells.
fn cut_at_rules(piece: Piece, down: &[(f32, f32, f32)], out: &mut Vec<Piece>) {
    let middle = piece.middle();
    let rule = down
        .iter()
        .filter(|&&(x, y1, y2)| {
            y1 < middle && y2 > middle && x > piece.x + 0.15 && x < piece.right() - 0.15
        })
        .map(|r| r.0)
        .min_by(f32::total_cmp);
    let (Some(x), text) = (rule, piece.text()) else {
        return out.push(piece);
    };
    let count = piece.chars();
    let want = (x - piece.x) / piece.w * count as f32;
    let at = text
        .chars()
        .enumerate()
        .filter(|(_, c)| c.is_whitespace())
        .map(|(i, _)| i)
        .min_by(|a, b| {
            (*a as f32 - want)
                .abs()
                .total_cmp(&(*b as f32 - want).abs())
        });
    let Some(at) = at.filter(|a| (*a as f32 - want).abs() < 4.0 + 0.15 * count as f32) else {
        return out.push(piece);
    };
    let (mut left, mut right) = (piece.clone(), piece);
    let mut n = 0;
    let (mut a, mut b) = (Vec::new(), Vec::new());
    for run in &left.runs {
        let cut = at.saturating_sub(n).min(run.text.chars().count());
        let byte = run
            .text
            .char_indices()
            .nth(cut)
            .map_or(run.text.len(), |c| c.0);
        for (text, to) in [(&run.text[..byte], &mut a), (&run.text[byte..], &mut b)] {
            if !text.is_empty() {
                to.push(Run {
                    text: text.to_string(),
                    look: run.look,
                });
            }
        }
        n += run.text.chars().count();
    }
    (left.runs, right.runs) = (a, b);
    right.w = right.right() - x - 0.1;
    right.x = x + 0.1;
    left.w = x - 0.1 - left.x;
    left.trim();
    right.trim();
    if !left.runs.is_empty() {
        out.push(left);
    }
    if !right.runs.is_empty() {
        cut_at_rules(right, down, out);
    }
}

fn is_bullet(text: &str) -> bool {
    let mut c = text.trim().chars();
    matches!((c.next(), c.next()), (Some(c), None)
        if matches!(c, '•' | '◦' | '▪' | '▫' | '‣' | '·' | '●' | '○' | '■' | '□' | '–' | '—' | '-' | '*' | '➢' | '✓' | '➔')
            || ('\u{e000}'..='\u{f8ff}').contains(&c))
}

/// `1.`, `12)`, `(a)`, `iv.`
fn is_number(text: &str) -> bool {
    let t = text.trim();
    let inner = t.trim_start_matches('(').trim_end_matches(['.', ')']);
    inner.len() < t.len()
        && !inner.is_empty()
        && inner.len() <= 4
        && (inner.chars().all(|c| c.is_ascii_digit())
            || inner.len() == 1 && inner.chars().all(|c| c.is_ascii_alphabetic())
            || inner.chars().all(|c| "ivxIVX".contains(c)))
}

// ---- headers, footers -------------------------------------------------------------------------

/// Page numbers, and what stands at the top or bottom of most pages, would end up in the middle of
/// the flowing text.
fn drop_page_furniture(pages: &mut [Page]) {
    let at_edge = |p: &Piece, h: f32| p.y + p.h < 0.09 * h || p.y > 0.91 * h;
    let shape = |p: &Piece| {
        let mut out = String::new();
        for c in p.text().chars().filter(|c| !c.is_whitespace()) {
            match c {
                c if c.is_ascii_digit() && out.ends_with('#') => {}
                c if c.is_ascii_digit() => out.push('#'),
                c => out.extend(c.to_lowercase()),
            }
        }
        out
    };
    let mut seen: HashMap<String, usize> = HashMap::new();
    for page in pages.iter() {
        let mut here: Vec<String> = page
            .pieces
            .iter()
            .filter(|p| at_edge(p, page.h))
            .map(shape)
            .collect();
        here.sort();
        here.dedup();
        for s in here {
            *seen.entry(s).or_default() += 1;
        }
    }
    let count = pages.len();
    for page in pages {
        let h = page.h;
        page.pieces.retain(|p| {
            let s = shape(p);
            let number = count > 1 && matches!(s.as_str(), "#" | "-#-" | "–#–" | "#/#");
            let repeated = count > 2 && seen.get(&s).is_some_and(|n| *n * 2 > count);
            !(at_edge(p, h) && (number || repeated))
        });
    }
}

// ---- columns ----------------------------------------------------------------------------------

fn median(mut v: Vec<f32>) -> f32 {
    v.sort_by(f32::total_cmp);
    v.get(v.len() / 2).copied().unwrap_or(0.0)
}

/// The parts of a page in the order they are read: newspaper columns one after the other.
fn columns(pieces: Vec<Piece>, across: &[(f32, f32, f32)], depth: u32) -> Vec<Vec<Piece>> {
    const LINES: usize = 4;
    if pieces.len() < 2 * LINES || depth == 0 {
        return vec![pieces];
    }
    let is_text = |side: &[&Piece]| {
        let left = side.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        let right = side.iter().map(|p| p.right()).fold(0.0, f32::max);
        // Most letters stand in lines that fill the column (a chart's labels don't count for much).
        let full: Vec<_> = side
            .iter()
            .filter(|p| p.w > 0.6 * (right - left) && p.chars() >= 15)
            .collect();
        let count = |v: &mut dyn Iterator<Item = usize>| v.sum::<usize>();
        full.len() >= LINES
            && 5 * count(&mut full.iter().map(|p| p.chars()))
                > 3 * count(&mut side.iter().map(|p| p.chars()))
    };
    let mut best: Option<(usize, f32, f32, f32)> = None;
    let mut edges: Vec<f32> = pieces.iter().map(|p| p.x).collect();
    edges.sort_by(f32::total_cmp);
    edges.dedup_by(|a, b| *a - *b < 0.2);
    for edge in edges {
        let g = edge - 0.05;
        // Lines across the gutter part the page into bands.
        let mut bands = vec![(0.0f32, f32::MAX)];
        let mut crossing: Vec<&Piece> = pieces
            .iter()
            .filter(|p| p.x < g - 0.05 && p.right() > g + 0.05)
            .collect();
        crossing.sort_by(|a, b| a.y.total_cmp(&b.y));
        for p in crossing {
            let last = bands.last_mut().unwrap();
            last.1 = p.middle();
            bands.push((p.middle(), f32::MAX));
        }
        for (top, bottom) in bands {
            let band: Vec<&Piece> = pieces
                .iter()
                .filter(|p| p.middle() > top && p.middle() < bottom)
                .collect();
            let (left, right): (Vec<&Piece>, Vec<&Piece>) = band.iter().partition(|p| p.x < g);
            let rules = across
                .iter()
                .filter(|&&(y, x1, x2)| y > top && y < bottom && x1 < g - 0.5 && x2 > g + 0.5)
                .count();
            let gutter = g - left.iter().map(|p| p.right()).fold(0.0, f32::max);
            if rules < 3
                && gutter > 0.25
                && is_text(&left)
                && is_text(&right)
                && best.is_none_or(|b| band.len() > b.0)
            {
                best = Some((band.len(), g, top, bottom));
            }
        }
    }
    let Some((_, g, top, bottom)) = best else {
        return vec![pieces];
    };
    let mut parts: [Vec<Piece>; 4] = Default::default();
    for p in pieces {
        let m = p.middle();
        let to = match () {
            () if m <= top => 0,
            () if m >= bottom => 3,
            () if p.x < g => 1,
            () => 2,
        };
        parts[to].push(p);
    }
    parts
        .into_iter()
        .filter(|p| !p.is_empty())
        .flat_map(|p| columns(p, across, depth - 1))
        .collect()
}

// ---- blocks -----------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum Kind {
    Text,
    Heading(u8),
    /// A list item, with how far it is set in.
    Bullet,
    /// A line with its own number, kept as it is.
    Numbered,
}

#[derive(Clone, Debug)]
struct Paragraph {
    kind: Kind,
    runs: Vec<Run>,
    size: f32,
    indent: f32,
    centered: bool,
    /// The last line reached the edge: the text may go on on the next page.
    open: bool,
}

#[derive(Clone, Debug)]
enum Block {
    Paragraph(Paragraph),
    Table {
        /// The width of each column.
        widths: Vec<f32>,
        rows: Vec<Vec<Vec<Run>>>,
        ruled: bool,
    },
    Picture(Picture),
    NewPage,
}

struct Row {
    cells: Vec<Piece>,
}

impl Row {
    fn top(&self) -> f32 {
        self.cells.iter().map(|c| c.y).fold(f32::MAX, f32::min)
    }
    fn bottom(&self) -> f32 {
        self.cells.iter().map(|c| c.y + c.h).fold(0.0, f32::max)
    }
}

fn rows_of(mut pieces: Vec<Piece>) -> Vec<Row> {
    pieces.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut rows: Vec<Row> = Vec::new();
    for p in pieces {
        match rows
            .last_mut()
            .filter(|r| r.cells.iter().any(|c| beside(c, &p)))
        {
            Some(row) => row.cells.push(p),
            None => rows.push(Row { cells: vec![p] }),
        }
    }
    for r in &mut rows {
        r.cells.sort_by(|a, b| a.x.total_cmp(&b.x));
    }
    rows
}

/// Adds `next` to `runs` with what belongs between two lines: a space, nothing after a hyphen that
/// parted a word, nothing between Chinese or Japanese signs.
fn append(runs: &mut Vec<Run>, next: &[Run]) {
    let first = next.iter().flat_map(|r| r.text.chars()).next();
    if let (Some(last), Some(first)) = (runs.last_mut(), first) {
        let end = last.text.chars().next_back();
        let before = last.text.chars().rev().nth(1);
        // "English-" and "to-German" were one word with hyphens.
        let word: String = next
            .iter()
            .flat_map(|r| r.text.chars())
            .take_while(|c| !c.is_whitespace())
            .collect();
        let wide = |c: char| {
            ('\u{2e80}'..='\u{9fff}').contains(&c) || ('\u{ff00}'..='\u{ffef}').contains(&c)
        };
        match end {
            Some('-' | '\u{ad}')
                if first.is_lowercase() && before.is_some_and(char::is_alphabetic) =>
            {
                if !word.contains('-') {
                    last.text.pop();
                }
            }
            Some(e) if e.is_whitespace() || wide(e) && wide(first) => {}
            _ => last.text.push(' '),
        }
    }
    for r in next {
        match runs.last_mut() {
            Some(last) if last.look == r.look => last.text.push_str(&r.text),
            _ => runs.push(r.clone()),
        }
    }
}

/// The rows from `from` that make a table: how many, and where its columns part.
fn table_at(rows: &[Row], from: usize, page: &Page) -> Option<(usize, Vec<f32>, bool)> {
    let is_item = |r: &Row| {
        r.cells.len() == 2 && (is_bullet(&r.cells[0].text()) || is_number(&r.cells[0].text()))
    };
    if rows[from].cells.len() < 2 || is_item(&rows[from]) {
        return None;
    }
    let mut end = from + 1;
    let mut last = from;
    while end < rows.len() {
        let (before, row) = (&rows[end - 1], &rows[end]);
        let step = row.top() - before.bottom();
        let height = row.bottom() - row.top();
        let ruled = page
            .across
            .iter()
            .any(|&(y, ..)| y > before.top() + 0.1 && y < row.bottom());
        if is_item(row) || step > if ruled { 4.0 * height } else { 1.6 * height } {
            break;
        }
        if row.cells.len() > 1 {
            last = end;
        } else if end - last > 3 {
            break;
        }
        end += 1;
    }
    let (top, bottom) = (rows[from].top(), rows[last].bottom());
    // The last cell of a ruled table can have more lines.
    let floor = page
        .across
        .iter()
        .map(|r| r.0)
        .filter(|y| *y > bottom - 0.1)
        .fold(f32::MAX, f32::min);
    let ruled_down: Vec<f32> = {
        let mut lines: Vec<(f32, f32)> = page
            .down
            .iter()
            .map(|&(x, y1, y2)| (x, y2.min(bottom) - y1.max(top)))
            .filter(|l| l.1 > 0.0)
            .collect();
        lines.sort_by(|a, b| a.0.total_cmp(&b.0));
        // The same line can be drawn in pieces, and twice.
        let mut sums: Vec<(f32, f32)> = Vec::new();
        for (x, long) in lines {
            match sums.last_mut().filter(|s| x - s.0 < 0.25) {
                Some(s) => s.1 += long,
                None => sums.push((x, long)),
            }
        }
        let v: Vec<f32> = sums
            .iter()
            .filter(|s| s.1 > 0.6 * (bottom - top))
            .map(|s| s.0)
            .collect();
        v
    };
    let ruled = ruled_down.len() >= 3;
    if ruled {
        while last + 1 < rows.len() && rows[last + 1].bottom() < floor && floor < f32::MAX {
            last += 1;
        }
    }
    let count = last + 1 - from;
    let part = &rows[from..=last];
    if count < 2 || part.iter().filter(|r| r.cells.len() > 1).count() < 2 {
        return None;
    }
    let left = part
        .iter()
        .flat_map(|r| &r.cells)
        .map(|c| c.x)
        .fold(f32::MAX, f32::min);
    let right = part
        .iter()
        .flat_map(|r| &r.cells)
        .map(|c| c.right())
        .fold(0.0, f32::max);
    let edges = if ruled {
        let mut v = ruled_down;
        // Tables without an outer line.
        if v[0] > left + 0.3 {
            v.insert(0, left);
        }
        if v[v.len() - 1] < right - 0.3 {
            v.push(right);
        }
        v
    } else {
        // Columns are where text stands in any row.
        let mut spans: Vec<(f32, f32)> = part
            .iter()
            .flat_map(|r| &r.cells)
            .map(|c| (c.x, c.right()))
            .collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f32, f32)> = Vec::new();
        for s in spans {
            match merged.last_mut().filter(|m| s.0 < m.1 + 0.1) {
                Some(m) => m.1 = m.1.max(s.1),
                None => merged.push(s),
            }
        }
        let mut v: Vec<f32> = merged.iter().map(|m| m.0).collect();
        v.push(right);
        v
    };
    (edges.len() > 2).then_some((count, edges, ruled))
}

fn make_table(rows: &[Row], edges: &[f32], ruled: bool, page: &Page) -> Block {
    let cols = edges.len() - 1;
    let mut out: Vec<Vec<Vec<Run>>> = Vec::new();
    let mut before: Option<&Row> = None;
    for row in rows {
        let line_between = before.is_none_or(|b| {
            page.across.iter().any(|&(y, x1, x2)| {
                y > b.top() + 0.1 && y < row.top() + 0.15 && x2 > edges[0] && x1 < edges[cols]
            })
        });
        let close =
            before.is_some_and(|b| row.top() - b.bottom() < 0.5 * (row.bottom() - row.top()));
        let col = |c: &Piece| {
            let at = c.x + 0.15;
            edges[1..cols].iter().filter(|e| at >= **e).count()
        };
        let goes_on = if ruled && page.across.len() > 2 {
            !line_between
        } else {
            // A second line of a cell: nothing stands in the first column.
            close && row.cells.iter().all(|c| col(c) > 0)
        };
        if !goes_on || out.is_empty() {
            out.push(vec![Vec::new(); cols]);
        }
        let to = out.last_mut().unwrap();
        for c in &row.cells {
            append(&mut to[col(c)], &c.runs);
        }
        before = Some(row);
    }
    Block::Table {
        widths: edges.windows(2).map(|w| w[1] - w[0]).collect(),
        rows: out,
        ruled,
    }
}

fn blocks_of(pieces: Vec<Piece>, looks: &[Look], page: &Page) -> Vec<(f32, Block)> {
    let left = pieces.iter().map(|p| p.x).fold(f32::MAX, f32::min);
    let page_left = left;
    let rows = rows_of(pieces);
    let steps: Vec<f32> = rows
        .windows(2)
        .map(|w| w[1].top() - w[0].top())
        .filter(|s| *s < 2.0)
        .collect();
    let step = median(steps);
    // Lines that follow each other closely have edges of their own (an abstract is set in).
    let mut edges: Vec<(f32, f32)> = Vec::new();
    let mut start = 0;
    for i in 0..rows.len() {
        if i + 1 == rows.len() || rows[i + 1].top() - rows[i].top() > 1.6 * step {
            let part = rows[start..=i].iter().flat_map(|r| &r.cells);
            let edge = part.fold((f32::MAX, 0.0f32), |e, c| {
                (e.0.min(c.x), e.1.max(c.right()))
            });
            edges.resize(i + 1, edge);
            start = i + 1;
        }
    }

    let mut out: Vec<(f32, Block)> = Vec::new();
    // The paragraph being put together, its last line, and where its second line begins.
    let mut last: Option<(Piece, f32, usize)> = None;
    let mut i = 0;
    while i < rows.len() {
        if let Some((count, edges, ruled)) = table_at(&rows, i, page) {
            let table = make_table(&rows[i..i + count], &edges, ruled, page);
            out.push((rows[i].top(), table));
            last = None;
            i += count;
            continue;
        }
        let row = &rows[i];
        let (left, right) = edges[i];
        i += 1;
        let top = row.top();
        let mut cells = row.cells.clone();
        let mut kind = Kind::Text;
        let mut indent = cells[0].x - page_left;
        if cells.len() > 1 && is_bullet(&cells[0].text()) {
            cells.remove(0);
            kind = Kind::Bullet;
        } else if let Some(first) = cells[0].runs.first_mut()
            && let Some((mark, rest)) = first.text.split_once(' ')
            && is_bullet(mark)
            && mark != "-"
        {
            first.text = rest.trim_start().to_string();
            cells[0].trim();
            kind = Kind::Bullet;
        } else if is_number(cells[0].text().split(' ').next().unwrap_or_default()) {
            kind = Kind::Numbered;
        }
        // What stands apart on one line and is no table keeps a wide gap.
        // In running text it is only a stretched space.
        let mut line = cells.remove(0);
        let spans = cells.last().map_or(0.0, Piece::right) - line.x > 0.9 * (right - left);
        for c in cells {
            let stretched = spans && c.x - line.right() < 3.0 * em(looks, &line);
            if let Some(r) = line.runs.last_mut() {
                r.text.push(if stretched { ' ' } else { '\t' });
            }
            line.w = c.right() - line.x;
            line.runs.extend(c.runs);
        }
        if line.runs.is_empty() {
            continue;
        }
        let look = &looks[line.look()];
        let centered = kind == Kind::Text
            && (line.x + line.w / 2.0 - page.w / 2.0).abs() < 0.25
            && line.x - page_left > 0.8
            // The widest line of a centred text, or one that is set in on both sides of it.
            && (line.x - left > 0.3 || i == rows.len() || rows[i].top() - top > 1.6 * step
                || (rows[i].cells[0].x - line.x).abs() > 0.2);

        let goes_on = kind == Kind::Text
            && last.as_ref().is_some_and(|(before, start, lines)| {
                let Some((_, Block::Paragraph(p))) = out.last() else {
                    return false;
                };
                let old = &looks[before.look()];
                let same_look = (old.size - look.size).abs() < 0.6
                    && (old.bold == look.bold || line.runs.len() > 1 || before.runs.len() > 1);
                let near = line.y - before.y < (1.3 * step).max(1.5 * em(looks, &line));
                // Would the first word have fitted on the line before? Then the break is meant.
                let word = line
                    .text()
                    .split(' ')
                    .next()
                    .map_or(0, |w| w.chars().count()) as f32;
                let word = line.w * word / line.chars().max(1) as f32;
                let full = before.right() + word + 0.3 * em(looks, &line) > right - 0.15;
                let aligned = match lines {
                    // The first line can be set in, or hang out before a list item's text.
                    1 => line.x < before.x + 0.35 || p.kind != Kind::Text,
                    _ => (line.x - start).abs() < 0.35,
                };
                same_look && near && (full && aligned || centered && p.centered)
            });
        let full = line.right() > right - 0.12 * (right - left);
        if goes_on && let Some((_, Block::Paragraph(p))) = out.last_mut() {
            append(&mut p.runs, &line.runs);
            p.centered &= centered;
            p.open = full;
            let lines = last.as_ref().map_or(1, |l| l.2) + 1;
            last = Some((line.clone(), line.x, lines));
            continue;
        }
        if centered {
            indent = 0.0;
        }
        out.push((
            top,
            Block::Paragraph(Paragraph {
                kind,
                size: look.size,
                runs: line.runs.clone(),
                indent: if indent < 0.3 { 0.0 } else { indent },
                centered,
                open: full,
            }),
        ));
        last = Some((line.clone(), line.x, 1));
    }
    out
}

/// Sizes clearly above the text's own are headings.
fn mark_headings(blocks: &mut [Block]) -> f32 {
    let mut letters: BTreeMap<i32, usize> = BTreeMap::new();
    let key = |size: f32| (size * 2.0).round() as i32;
    for b in blocks.iter() {
        if let Block::Paragraph(p) = b {
            *letters.entry(key(p.size)).or_default() +=
                p.runs.iter().map(|r| r.text.chars().count()).sum::<usize>();
        }
    }
    let body = letters
        .iter()
        .max_by_key(|(_, n)| **n)
        .map_or(22, |(s, _)| *s);
    let mut large: Vec<i32> = Vec::new();
    let is_heading = |p: &Paragraph| {
        p.kind != Kind::Bullet
            && key(p.size) as f32 >= 1.15 * body as f32
            && p.runs.iter().map(|r| r.text.chars().count()).sum::<usize>() <= 200
    };
    for b in blocks.iter() {
        if let Block::Paragraph(p) = b
            && is_heading(p)
        {
            large.push(key(p.size));
        }
    }
    large.sort_by(|a, b| b.cmp(a));
    large.dedup();
    for b in blocks {
        if let Block::Paragraph(p) = b
            && is_heading(p)
        {
            let level = large.iter().position(|s| *s == key(p.size)).unwrap_or(0);
            p.kind = Kind::Heading(level.min(2) as u8 + 1);
        }
    }
    body as f32 / 2.0
}

// ---- the document -----------------------------------------------------------------------------

pub struct Flow {
    /// A flat text document (`.fodt`).
    pub document: String,
    pub words: usize,
    /// Pages that are only a picture: scanned, their text can't be taken over.
    pub scanned: usize,
    /// Text up the side of a page, and charts, are left out.
    pub left_out: bool,
}

/// `drawing` is LibreOffice's flat drawing (`.fodg`) of the PDF.
pub fn flow(drawing: &str) -> Flow {
    let Drawing { looks, mut pages } = parse(drawing);
    let mut scanned = 0;
    let mut left_out = false;
    for page in &mut pages {
        let letters = |v: &[Piece]| v.iter().map(Piece::chars).sum::<usize>();
        if letters(&page.turned) > letters(&page.pieces) {
            // A page that lies on its side.
            let turned = std::mem::take(&mut page.turned);
            page.pieces.extend(turned);
        }
        left_out |= !page.turned.is_empty() || page.shapes > 25;
        join_lines(&looks, page);
        let whole = |p: &Picture, page: &Page| p.w > 0.9 * page.w && p.h > 0.9 * page.h;
        if page.pieces.is_empty() {
            scanned += page.pictures.iter().any(|p| whole(p, page)) as usize;
        } else {
            // Behind the text: a background, or the scan the text was read from.
            let (w, h) = (page.w, page.h);
            page.pictures.retain(|p| !(p.w > 0.9 * w && p.h > 0.9 * h));
        }
    }
    drop_page_furniture(&mut pages);

    let mut blocks: Vec<Block> = Vec::new();
    let mut new_page = false;
    for page in &mut pages {
        let pieces = std::mem::take(&mut page.pieces);
        let bottom = pieces.iter().map(|p| p.y + p.h).fold(0.0, f32::max);
        let mut here: Vec<Block> = Vec::new();
        let mut pictures = std::mem::take(&mut page.pictures);
        pictures.sort_by(|a, b| b.y.total_cmp(&a.y));
        for part in columns(pieces, &page.across, 4) {
            for (top, block) in blocks_of(part, &looks, page) {
                while pictures.last().is_some_and(|p| p.y < top) {
                    here.extend(pictures.pop().map(Block::Picture));
                }
                here.push(block);
            }
        }
        while let Some(p) = pictures.pop() {
            here.push(Block::Picture(p));
        }
        if new_page && !here.is_empty() {
            blocks.push(Block::NewPage);
        } else if let (Some(Block::Paragraph(a)), Some(Block::Paragraph(b))) =
            (blocks.last_mut(), here.first())
        {
            // A paragraph that goes on on the next page.
            let ends = a.runs.last().is_some_and(|r| {
                r.text
                    .trim_end()
                    .ends_with(['.', '!', '?', ':', '。', '"', '”'])
            });
            if a.open
                && !ends
                && b.kind == Kind::Text
                && !b.centered
                && (a.size - b.size).abs() < 0.6
            {
                append(&mut a.runs, &b.runs);
                a.open = b.open;
                here.remove(0);
            }
        }
        // A page that ends early was meant to end there.
        new_page = !here.is_empty() && bottom > 0.0 && bottom < 0.7 * page.h;
        blocks.append(&mut here);
    }
    let body = mark_headings(&mut blocks);
    let words = blocks
        .iter()
        .flat_map(|b| match b {
            Block::Paragraph(p) => vec![&p.runs],
            Block::Table { rows, .. } => rows.iter().flatten().collect(),
            _ => Vec::new(),
        })
        .flatten()
        .map(|r| r.text.split_whitespace().count())
        .sum();
    Flow {
        document: write(&blocks, &looks, &pages, body),
        words,
        scanned,
        left_out,
    }
}

const NAMESPACES: &str = r#"xmlns:office="urn:oasis:names:tc:opendocument:xmlns:office:1.0" xmlns:style="urn:oasis:names:tc:opendocument:xmlns:style:1.0" xmlns:text="urn:oasis:names:tc:opendocument:xmlns:text:1.0" xmlns:table="urn:oasis:names:tc:opendocument:xmlns:table:1.0" xmlns:draw="urn:oasis:names:tc:opendocument:xmlns:drawing:1.0" xmlns:fo="urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0" xmlns:svg="urn:oasis:names:tc:opendocument:xmlns:svg-compatible:1.0""#;

fn write(blocks: &[Block], looks: &[Look], pages: &[Page], body: f32) -> String {
    let (w, h) = pages.first().map_or((21.0, 29.7), |p| (p.w, p.h));
    let margin = 2.0f32.min(w / 8.0);
    let room = w - 2.0 * margin;
    // Every paragraph style in use, by its properties.
    let mut styles: Vec<(String, String)> = Vec::new();
    let mut text = String::new();
    let mut style = |family: &str, props: String| {
        let key = format!("{family}|{props}");
        let at = styles
            .iter()
            .position(|(k, _)| *k == key)
            .unwrap_or_else(|| {
                styles.push((key, props));
                styles.len() - 1
            });
        format!("A{at}")
    };
    let spans = |runs: &[Run], text: &mut String| {
        for r in runs {
            let mut parts = r.text.split('\t');
            let _ = write!(text, r#"<text:span text:style-name="T{}">"#, r.look);
            text.push_str(&escape(parts.next().unwrap_or_default()));
            for p in parts {
                text.push_str("<text:tab/>");
                text.push_str(&escape(p));
            }
            text.push_str("</text:span>");
        }
    };
    let mut breaks = false;
    let mut tables = 0;
    for block in blocks {
        let before = if std::mem::take(&mut breaks) {
            r#" fo:break-before="page""#
        } else {
            ""
        };
        match block {
            Block::NewPage => breaks = true,
            Block::Paragraph(p) => {
                let align = if p.centered { "center" } else { "start" };
                let indent = p.indent.min(room / 2.0);
                let (parent, place) = match p.kind {
                    Kind::Heading(n) => (format!("Heading_20_{n}"), String::new()),
                    Kind::Numbered => (
                        "Standard".into(),
                        format!(
                            r#" fo:margin-left="{:.2}cm" fo:text-indent="-0.6cm""#,
                            indent + 0.6
                        ),
                    ),
                    _ => (
                        "Standard".into(),
                        format!(r#" fo:margin-left="{indent:.2}cm""#),
                    ),
                };
                let name = style(
                    "paragraph",
                    format!(
                        r#"style:family="paragraph" style:parent-style-name="{parent}"><style:paragraph-properties fo:text-align="{align}"{place}{before}/>"#
                    ),
                );
                match p.kind {
                    Kind::Heading(n) => {
                        let _ = write!(
                            text,
                            r#"<text:h text:style-name="{name}" text:outline-level="{n}">"#
                        );
                        spans(&p.runs, &mut text);
                        text.push_str("</text:h>");
                    }
                    Kind::Bullet => {
                        let item = style(
                            "paragraph",
                            format!(
                                r#"style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties{before}/>"#
                            ),
                        );
                        let _ = write!(
                            text,
                            r#"<text:list text:style-name="Points"><text:list-item><text:p text:style-name="{item}">"#
                        );
                        spans(&p.runs, &mut text);
                        text.push_str("</text:p></text:list-item></text:list>");
                    }
                    _ => {
                        let _ = write!(text, r#"<text:p text:style-name="{name}">"#);
                        spans(&p.runs, &mut text);
                        text.push_str("</text:p>");
                    }
                }
            }
            Block::Table {
                widths,
                rows,
                ruled,
            } => {
                tables += 1;
                let sum: f32 = widths.iter().sum::<f32>().max(0.1);
                let fit = (room / sum).min(1.0);
                let name = style(
                    "table",
                    format!(
                        r#"style:family="table"><style:table-properties style:width="{:.2}cm" table:align="left" fo:margin-top="0.2cm" fo:margin-bottom="0.3cm"{before}/>"#,
                        sum * fit
                    ),
                );
                let _ = write!(
                    text,
                    r#"<table:table table:name="Table{tables}" table:style-name="{name}">"#
                );
                for w in widths {
                    let c = style(
                        "column",
                        format!(
                            r#"style:family="table-column"><style:table-column-properties style:column-width="{:.2}cm"/>"#,
                            w * fit
                        ),
                    );
                    let _ = write!(text, r#"<table:table-column table:style-name="{c}"/>"#);
                }
                let border = if *ruled {
                    "0.5pt solid #808080"
                } else {
                    "none"
                };
                let cell = style(
                    "cell",
                    format!(
                        r#"style:family="table-cell"><style:table-cell-properties fo:padding="0.1cm" fo:border="{border}"/>"#
                    ),
                );
                for row in rows {
                    text.push_str("<table:table-row>");
                    for runs in row {
                        let _ = write!(
                            text,
                            r#"<table:table-cell table:style-name="{cell}" office:value-type="string"><text:p text:style-name="Cell">"#
                        );
                        spans(runs, &mut text);
                        text.push_str("</text:p></table:table-cell>");
                    }
                    text.push_str("</table:table-row>");
                }
                text.push_str("</table:table>");
            }
            Block::Picture(p) => {
                let fit = (room / p.w.max(0.1))
                    .min((h - 5.0).max(3.0) / p.h.max(0.1))
                    .min(1.0);
                let name = style(
                    "paragraph",
                    format!(
                        r#"style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties{before}/>"#
                    ),
                );
                let _ = write!(
                    text,
                    r#"<text:p text:style-name="{name}"><draw:frame text:anchor-type="as-char" svg:width="{:.2}cm" svg:height="{:.2}cm"><draw:image><office:binary-data>{}</office:binary-data></draw:image></draw:frame></text:p>"#,
                    p.w * fit,
                    p.h * fit,
                    p.data
                );
            }
        }
    }

    let mut out = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?><office:document {NAMESPACES} office:version="1.3" office:mimetype="application/vnd.oasis.opendocument.text"><office:styles><style:style style:name="Standard" style:family="paragraph" style:class="text"><style:paragraph-properties fo:margin-bottom="0.2cm"/><style:text-properties fo:font-size="{body}pt"/></style:style>"#
    );
    for n in 1..=3 {
        let _ = write!(
            out,
            r#"<style:style style:name="Heading_20_{n}" style:display-name="Heading {n}" style:family="paragraph" style:parent-style-name="Standard" style:next-style-name="Standard" style:default-outline-level="{n}" style:class="text"><style:paragraph-properties fo:margin-top="0.4cm" fo:margin-bottom="0.2cm" fo:keep-with-next="always"/></style:style>"#
        );
    }
    out.push_str("</office:styles><office:automatic-styles>");
    out.push_str(r#"<text:list-style style:name="Points"><text:list-level-style-bullet text:level="1" text:bullet-char="•"><style:list-level-properties text:list-level-position-and-space-mode="label-alignment"><style:list-level-label-alignment text:label-followed-by="listtab" fo:text-indent="-0.6cm" fo:margin-left="1.2cm"/></style:list-level-properties></text:list-level-style-bullet></text:list-style><style:style style:name="Cell" style:family="paragraph" style:parent-style-name="Standard"><style:paragraph-properties fo:margin-bottom="0cm"/></style:style>"#);

    for (i, l) in looks.iter().enumerate() {
        if !text.contains(&format!(r#""T{i}""#)) {
            continue;
        }
        let font = if l.font.is_empty() {
            String::new()
        } else {
            format!(r#" fo:font-family="{}""#, escape(&l.font))
        };
        let _ = write!(
            out,
            r#"<style:style style:name="T{i}" style:family="text"><style:text-properties fo:font-size="{}pt" fo:font-weight="{}" fo:font-style="{}" fo:color="{}"{}{font}/></style:style>"#,
            l.size,
            if l.bold { "bold" } else { "normal" },
            if l.italic { "italic" } else { "normal" },
            escape(&l.color),
            if l.raised {
                r#" style:text-position="super 58%""#
            } else {
                ""
            },
        );
    }
    for (i, (_, props)) in styles.iter().enumerate() {
        let _ = write!(
            out,
            r#"<style:style style:name="A{i}" {props}</style:style>"#
        );
    }
    let _ = write!(
        out,
        r#"<style:page-layout style:name="Page"><style:page-layout-properties fo:page-width="{w:.2}cm" fo:page-height="{h:.2}cm" style:print-orientation="{}" fo:margin="{margin:.2}cm"/></style:page-layout></office:automatic-styles><office:master-styles><style:master-page style:name="Standard" style:page-layout-name="Page"/></office:master-styles><office:body><office:text>{text}</office:text></office:body></office:document>"#,
        if w > h { "landscape" } else { "portrait" }
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (x, y, width, style, text)
    type Line<'a> = (f32, f32, f32, &'a str, &'a str);

    /// A drawing like LibreOffice's: lines on one page or more.
    fn drawing(pages: &[&[Line]], shapes: &str) -> String {
        let style = |n: &str, props: &str| {
            format!(
                r#"<style:style style:name="{n}" style:family="text"><style:text-properties {props}/></style:style>"#
            )
        };
        let mut out = format!(
            "<office:document><style:page-layout style:name=\"L\"><style:page-layout-properties fo:page-width=\"21cm\" fo:page-height=\"29.7cm\"/></style:page-layout>{}{}{}<style:master-page style:name=\"M\" style:page-layout-name=\"L\"/>",
            style("n", r#"fo:font-size="12pt""#),
            style("b", r#"fo:font-size="12pt" fo:font-weight="bold""#),
            style("h", r#"fo:font-size="20pt" fo:font-weight="bold""#),
        );
        for page in pages {
            out.push_str(r#"<draw:page draw:master-page-name="M">"#);
            for (x, y, w, s, t) in *page {
                let _ = write!(
                    out,
                    r#"<draw:frame svg:width="{w}cm" svg:height="0.45cm" svg:x="{x}cm" svg:y="{y}cm"><draw:text-box><text:p><text:span text:style-name="{s}">{t}</text:span></text:p></draw:text-box></draw:frame>"#
                );
            }
            out.push_str(shapes);
            out.push_str("</draw:page>");
        }
        out
    }

    /// The document in short: one line per block.
    fn short(flow: &Flow) -> String {
        let body = flow.document.split("<office:text>").nth(1).unwrap();
        let mut out = String::new();
        for e in read(body) {
            match e {
                Xml::Start("text:h", ..) => out.push_str("# "),
                Xml::Start("text:list-item", ..) => out.push_str("* "),
                Xml::End("table:table-cell") => out.push_str("| "),
                Xml::End("text:h" | "text:p") if !out.ends_with("| ") => out.push('\n'),
                Xml::Start("text:tab", ..) => out.push('\t'),
                Xml::Text(t) => out.push_str(&plain(t)),
                Xml::End("office:text") => break,
                _ => {}
            }
        }
        out.replace("\n| ", "| ")
    }

    #[test]
    fn lines_become_paragraphs_headings_and_lists() {
        let d = drawing(
            &[&[
                (2.0, 2.0, 6.0, "h", "A title &amp; more"),
                (
                    2.0,
                    3.2,
                    17.0,
                    "n",
                    "The first line of a paragraph that goes on and on until the inter-",
                ),
                (
                    2.0,
                    3.7,
                    16.9,
                    "n",
                    "national edge of the page, where it breaks and then goes on a little more",
                ),
                (2.0, 4.2, 5.0, "n", "and ends here."),
                (2.0, 4.7, 6.0, "n", "A short second one."),
                (2.7, 5.4, 0.4, "n", "•"),
                (3.2, 5.4, 3.0, "n", "First point"),
                (2.7, 5.9, 0.4, "n", "•"),
                (3.2, 5.9, 3.0, "n", "Second point"),
            ]],
            "",
        );
        assert_eq!(
            short(&flow(&d)),
            "# A title & more\nThe first line of a paragraph that goes on and on until the international edge of the page, where it breaks and then goes on a little more and ends here.\nA short second one.\n* First point\n* Second point\n"
        );
    }

    #[test]
    fn a_ruled_table_is_a_table() {
        let rules: String = [2.0, 5.0, 9.0]
            .iter()
            .map(|x| {
                format!(
                    r#"<draw:line svg:x1="{x}cm" svg:y1="4.9cm" svg:x2="{x}cm" svg:y2="6.9cm"/>"#
                )
            })
            .chain([4.9, 5.5, 6.9].iter().map(|y| {
                format!(r#"<draw:line svg:x1="2cm" svg:y1="{y}cm" svg:x2="9cm" svg:y2="{y}cm"/>"#)
            }))
            .collect();
        let d = drawing(
            &[&[
                // One line over two cells, as LibreOffice gives it.
                (3.8, 5.0, 2.9, "b", "Name Amount"),
                (2.1, 5.7, 2.0, "n", "Rent and"),
                (5.1, 5.7, 2.0, "n", "1200"),
                (2.1, 6.2, 2.0, "n", "heating"),
            ]],
            &rules,
        );
        assert_eq!(short(&flow(&d)), "Name| Amount| Rent and heating| 1200| ");
    }

    #[test]
    fn newspaper_columns_are_read_one_after_the_other() {
        let mut lines: Vec<Line> = vec![(6.0, 2.0, 9.0, "h", "Over both")];
        for i in 0..6 {
            let y = 4.0 + i as f32 * 0.5;
            lines.push((2.0, y, 8.0, "n", "left words that fill the line"));
            lines.push((11.0, y + 0.1, 8.0, "n", "right words that fill the line"));
        }
        let said = short(&flow(&drawing(&[&lines], "")));
        let (left, right) = (said.rfind("left").unwrap(), said.find("right").unwrap());
        assert!(said.starts_with("# Over both") && left < right, "{said}");
    }

    #[test]
    fn page_numbers_go_and_a_paragraph_goes_on_over_the_page() {
        let one = [
            (
                2.0,
                25.5,
                17.0,
                "n",
                "A paragraph that reaches the end of the page and then simply",
            ),
            (10.0, 28.0, 0.4, "n", "1"),
        ];
        let two = [
            (
                2.0,
                2.0,
                17.0,
                "n",
                "goes on, on the next one, as if there were no pages at all, which",
            ),
            (2.0, 2.5, 4.0, "n", "is right."),
            (10.0, 28.0, 0.4, "n", "2"),
        ];
        assert_eq!(
            short(&flow(&drawing(&[&one, &two], ""))),
            "A paragraph that reaches the end of the page and then simply goes on, on the next one, as if there were no pages at all, which is right.\n"
        );
    }

    #[test]
    fn odd_input_does_no_harm() {
        for bad in [
            "",
            "<",
            "<a",
            "<draw:page><draw:frame svg:x=\"NaNcm\"",
            "<draw:page></draw:page>",
            "&&&;",
        ] {
            assert_eq!(flow(bad).words, 0, "{bad:?}");
        }
        assert_eq!(plain("a &lt;b&gt; &#65;&#x42; &unknown; &"), "a <b> AB  &");
        assert!(is_turned("rotate (1.5707963267949) translate (1cm 2cm)"));
        assert!(!is_turned("rotate (0) translate (1cm 2cm)") && !is_turned("translate (1cm 2cm)"));
        assert_eq!(known_font("ABCDEF+NimbusRomNo9L-Regu"), "Times New Roman");
        assert_eq!(known_font("Garamond-Italic"), "Garamond");
    }
}

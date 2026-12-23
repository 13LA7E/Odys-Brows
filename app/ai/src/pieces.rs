//! A paragraph of a page as a translator sees it (Q-09), and back. A sentence with a link or bold
//! words in it is several pieces of text on the page, but has to be translated as one. The pieces
//! go in tags; the answer may have moved, split or dropped them, and has to fit the page again.

use serde::{Deserialize, Serialize};

/// One piece of text: which element of the paragraph it is in (0: none, it is the paragraph's
/// own), the text, and whether it stays as it is (a bit of code or a footnote's number in a
/// sentence; in no element: a space between two).
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub struct Piece(pub u32, pub String, pub bool);

/// A translated paragraph, ready to be put in the page.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Done {
    /// The new text of every piece.
    pub texts: Vec<String>,
    /// The paragraph's elements in their new order, if that changed.
    pub order: Option<Vec<u32>>,
    /// Translated as one text, whose own spaces count. Otherwise piece by piece.
    pub whole: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tags {
    /// `<x1>`: what language models keep best.
    Numbered,
    /// `<i id="1">` and escaped text, for a translator that reads HTML.
    Html,
}

/// Where `wanted` (or a word much like it: "Wittelsbacher" for "Wittelsbach") is in `text`.
fn find_like(text: &str, wanted: &str) -> Option<(usize, usize)> {
    let wanted = wanted.trim().to_lowercase();
    let first = wanted.chars().next().filter(|c| c.is_alphanumeric())?;
    let whole_word = |from: usize, to: usize| {
        !text[..from]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
            && !text[to..].chars().next().is_some_and(char::is_alphanumeric)
    };
    let starts = || {
        text.char_indices()
            .filter(|(_, c)| c.to_lowercase().next() == Some(first))
            .map(|(i, _)| i)
    };
    for from in starts() {
        let mut to = from;
        let mut left = wanted.as_str();
        for c in text[from..].chars() {
            let small: String = c.to_lowercase().collect();
            let Some(rest) = left.strip_prefix(small.as_str()) else {
                break;
            };
            left = rest;
            to += c.len_utf8();
        }
        if left.is_empty() && whole_word(from, to) {
            return Some((from, to));
        }
    }
    if wanted.contains(char::is_whitespace) {
        return None;
    }
    let length = wanted.chars().count();
    starts()
        .filter_map(|from| {
            let word: String = text[from..]
                .chars()
                .take_while(|c| c.is_alphanumeric())
                .collect();
            let same = word
                .to_lowercase()
                .chars()
                .zip(wanted.chars())
                .take_while(|(a, b)| a == b)
                .count();
            let to = from + word.len();
            (same >= 5 && same * 10 >= length * 7 && whole_word(from, to))
                .then_some((same, from, to))
        })
        .max_by_key(|f| f.0)
        .map(|(_, from, to)| (from, to))
}

pub fn encode(pieces: &[Piece], tags: Tags) -> String {
    let mut out = String::new();
    for (i, Piece(element, text, _)) in pieces.iter().enumerate() {
        let text = match tags {
            Tags::Numbered => text.clone(),
            Tags::Html => escape(text),
        };
        match (element, tags) {
            (0, _) => out.push_str(&text),
            (_, Tags::Numbered) => out.push_str(&format!("<x{i}>{text}</x{i}>")),
            (_, Tags::Html) => out.push_str(&format!("<i id=\"{i}\">{text}</i>")),
        }
    }
    out
}

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn unescape(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&nbsp;", "\u{a0}")
        .replace("&amp;", "&")
}

/// The answer cut at its tags: the piece each part belongs to, and its text. `None` if the tags
/// make no sense.
fn cut(text: &str, tags: Tags) -> Option<Vec<(Option<usize>, String)>> {
    let mut parts: Vec<(Option<usize>, String)> = Vec::new();
    let mut inside: Option<usize> = None;
    let mut rest = text;
    let mut add = |inside: Option<usize>, text: &str| {
        // (An empty tag still says where its word belongs.)
        if !text.is_empty() || inside.is_some() {
            let text = match tags {
                Tags::Html => unescape(text),
                Tags::Numbered => text.to_string(),
            };
            match parts.last_mut() {
                Some((k, t)) if *k == inside => t.push_str(&text),
                _ => parts.push((inside, text)),
            }
        }
    };
    let mut from = 0;
    while let Some(at) = rest[from..].find('<').map(|p| p + from) {
        let tag = &rest[at..];
        let end = tag.find('>').map(|e| (&tag[1..e], at + e + 1));
        let number = |s: &str| s.parse::<usize>().ok();
        let read = end.and_then(|(name, next)| match tags {
            Tags::Html if name == "/i" => Some((None, next)),
            Tags::Html => name
                .strip_prefix("i id=\"")
                .and_then(|n| n.strip_suffix('"'))
                .and_then(number)
                .map(|n| (Some(n), next)),
            Tags::Numbered => match name.strip_prefix("/x") {
                Some(n) => number(n).map(|_| (None, next)),
                None => name
                    .strip_prefix('x')
                    .and_then(number)
                    .map(|n| (Some(n), next)),
            },
        });
        match read {
            Some((now, next)) => {
                if now.is_some() == inside.is_some() {
                    return None; // one tag in another, or closed twice
                }
                add(inside, &rest[..at]);
                inside = now;
                rest = &rest[next..];
                from = 0;
            }
            None => from = at + 1, // just a "<"
        }
    }
    add(inside, rest);
    inside.is_none().then_some(parts)
}

/// Where the number `wanted` ("156.092", "31.") is in `text`, however it is written there. `free`:
/// which letters can be taken.
fn find_number(
    text: &[char],
    wanted: &str,
    free: &dyn Fn(usize) -> bool,
) -> Option<(usize, usize)> {
    let digits: Vec<char> = wanted.chars().filter(char::is_ascii_digit).collect();
    if digits.is_empty() {
        return None;
    }
    let digit = |i: usize| text.get(i).is_some_and(char::is_ascii_digit);
    (0..text.len()).find_map(|from| {
        if !digit(from) || (from > 0 && digit(from - 1)) {
            return None;
        }
        let (mut at, mut left) = (from, digits.iter().peekable());
        while let Some(next) = left.peek() {
            let c = *text.get(at)?;
            if c == **next {
                left.next();
            } else if !(digit(at + 1) && !c.is_alphanumeric()) {
                return None;
            }
            at += 1;
        }
        (!digit(at) && (from..at).all(free)).then_some((from, at))
    })
}

/// Where most of the words of `wanted` stand together in `text`: "the old bridge" for "Old
/// Bridge of Heidelberg".
fn find_words(text: &[char], wanted: &str, free: &dyn Fn(usize) -> bool) -> Option<(usize, usize)> {
    let small = |w: &str| w.to_lowercase();
    let wanted: Vec<String> = wanted
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(small)
        .collect();
    let mut words = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let end = (at..text.len())
            .find(|i| !text[*i].is_alphanumeric())
            .unwrap_or(text.len());
        if end > at {
            words.push((at, end, small(&text[at..end].iter().collect::<String>())));
        }
        at = end + 1;
    }
    let all: usize = wanted.iter().map(|w| w.chars().count()).sum();
    let mut best: Option<(usize, usize, usize)> = None;
    for first in 0..words.len() {
        let mut size = 0;
        for (from, to, word) in &words[first..] {
            if !wanted.contains(word) || !(*from..*to).all(free) {
                break;
            }
            size += to - from;
            if size >= 4 && size * 5 >= all * 2 && best.is_none_or(|(s, ..)| size > s) {
                best = Some((size, words[first].0, *to));
            }
        }
    }
    best.map(|(_, from, to)| (from, to))
}

/// Like the page's script, which decides what has words: "ⓘ" is a sign.
fn letter(c: char) -> bool {
    c.is_alphabetic() && !('\u{24b6}'..='\u{24e9}').contains(&c)
}

/// Fits the answer to the pieces. `None` if a piece with words in it is missing, or if words of
/// one element ended up in and out of another. `alone`: the pieces translated one by one, if that
/// was done already; a link that lost its tag is found again by them.
pub fn arrange(
    answer: &str,
    pieces: &[Piece],
    tags: Tags,
    alone: Option<&[String]>,
) -> Option<Done> {
    let cut = cut(answer, tags)?;
    if cut
        .iter()
        .any(|(k, _)| k.is_some_and(|k| pieces.get(k).is_none_or(|p| p.0 == 0)))
    {
        return None;
    }
    // The answer letter by letter, and whose each letter is.
    let mut text: Vec<char> = Vec::new();
    let mut whose: Vec<Option<usize>> = Vec::new();
    let mut empty = vec![None; pieces.len()];
    for (k, part) in &cut {
        if let (Some(k), true) = (k, part.is_empty()) {
            empty[*k] = Some(text.len());
        }
        text.extend(part.chars());
        whose.resize(text.len(), *k);
    }
    let mut taken = vec![false; text.len()];
    let has = |p: &Piece, what: fn(char) -> bool| p.1.chars().any(what);

    // What stays as it is has only its own words ("<1>git push command</1>"), wherever they are:
    // the tags may be a word off.
    for (k, piece) in pieces.iter().enumerate().filter(|(_, p)| p.2 && p.0 != 0) {
        let own: Vec<char> = piece.1.trim().chars().collect();
        let tag = whose.iter().position(|w| *w == Some(k));
        let place = (0..(text.len() + 1).saturating_sub(own.len()))
            .filter(|&i| {
                !own.is_empty()
                    && text[i..].starts_with(&own)
                    && !taken[i..i + own.len()].contains(&true)
            })
            .min_by_key(|&i| tag.map_or(0, |t| t.abs_diff(i)));
        let tagged: Vec<usize> = (0..text.len()).filter(|i| whose[*i] == Some(k)).collect();
        for &i in &tagged {
            whose[i] = None;
        }
        if let Some(from) = place {
            whose[from..from + own.len()].fill(Some(k));
            taken[from..from + own.len()].fill(true);
        } else if let ([at], [sign]) = (&tagged[..], &own[..])
            && !sign.is_ascii()
        {
            // "ⓘ" became "i".
            text[*at] = *sign;
            whose[*at] = Some(k);
            taken[*at] = true;
        }
        if place.is_none() && has(piece, letter) {
            return None; // changed: the page would show both
        }
    }

    // A link or a number that lost its tag is found by its words.
    for (k, piece) in pieces.iter().enumerate().filter(|(_, p)| !p.2 && p.0 != 0) {
        if (0..text.len()).any(|i| whose[i] == Some(k) && !text[i].is_whitespace()) {
            continue;
        }
        let words = has(piece, letter);
        let place = if words {
            let free = |i: usize| whose[i].is_none();
            // The word after its empty tag, once nothing else has helped.
            let next = || {
                let gap = empty[k].filter(|_| alone.is_some())?;
                let from = (gap..text.len()).find(|i| !text[*i].is_whitespace())?;
                let to = (from..text.len())
                    .find(|i| !text[*i].is_alphanumeric() && text[*i] != '-')
                    .unwrap_or(text.len());
                (to - from >= 4 && (from..to).all(free)).then_some((from, to))
            };
            let hint = alone.and_then(|a| a.get(k)).map_or("", String::as_str);
            // `find_like` counts bytes. It may take a word from its neighbour, whose tag was a
            // word too long.
            let line: String = (0..text.len())
                .map(|i| if taken[i] { '\u{0}' } else { text[i] })
                .collect();
            let letters = |(from, to): (usize, usize)| {
                let start = line[..from].chars().count();
                (start, start + line[from..to].chars().count())
            };
            find_like(&line, hint)
                .or_else(|| find_like(&line, &piece.1))
                .map(letters)
                .or_else(|| find_words(&text, hint, &free))
                .or_else(next)
        } else {
            find_number(&text, &piece.1, &|i| !taken[i])
        };
        match place {
            Some((from, to)) => {
                whose[from..to].fill(Some(k));
                taken[from..to].fill(true);
            }
            None if has(piece, char::is_numeric) && !words => return None, // it would be there twice
            None => {}
        }
    }
    let mut parts: Vec<(Option<usize>, String)> = Vec::new();
    for (c, k) in text.drain(..).zip(whose) {
        match parts.last_mut() {
            Some((last, t)) if *last == k => t.push(c),
            _ => parts.push((k, c.to_string())),
        }
    }
    // "<1>in</1> many places <1>there is resistance</1>": the longest part is the link, the
    // others are ordinary words. Parts with nothing but a space between belong together.
    let mut i = 0;
    while i + 2 < parts.len() {
        if parts[i].0.is_some() && parts[i].0 == parts[i + 2].0 && parts[i + 1].1.trim().is_empty()
        {
            let more = parts[i + 1].1.clone() + &parts[i + 2].1;
            parts[i].1.push_str(&more);
            parts.drain(i + 1..i + 3);
        } else {
            i += 1;
        }
    }
    let mut best = vec![None::<usize>; pieces.len()];
    for (at, (k, text)) in parts.iter().enumerate() {
        if let Some(k) = *k
            && !text.trim().is_empty()
            && best[k].is_none_or(|b: usize| parts[b].1.trim().len() < text.trim().len())
        {
            best[k] = Some(at);
        }
    }
    for (at, part) in parts.iter_mut().enumerate() {
        if part.0.is_some_and(|k| best[k] != Some(at)) {
            part.0 = None;
        }
    }

    let mut texts = vec![String::new(); pieces.len()];
    let mut original: Vec<u32> = pieces.iter().map(|p| p.0).filter(|e| *e != 0).collect();
    original.dedup();
    for (k, piece) in pieces.iter().enumerate() {
        if piece.2 || (piece.0 != 0 && best[k].is_none()) {
            if !piece.2 && piece.1.chars().any(letter) {
                return None;
            }
            texts[k] = piece.1.clone(); // an arrow, a bullet: stays where it is
        }
    }
    let all_there = (0..pieces.len()).all(|k| pieces[k].0 == 0 || best[k].is_some());
    let mut order: Vec<u32> = Vec::new();
    let mut last: Option<usize> = None;
    let mut waiting = String::new(); // text before the first element that has nowhere to go
    let next_element = |from: usize| parts[from..].iter().find_map(|p| p.0).map(|k| pieces[k].0);
    for (at, (k, text)) in parts.iter().enumerate() {
        if let Some(k) = *k {
            let element = pieces[k].0;
            if order.last() == Some(&element) {
                if last.is_some_and(|l| l > k) {
                    return None;
                }
            } else if order.contains(&element) {
                return None;
            } else {
                order.push(element);
            }
            if !pieces[k].2 {
                texts[k] = std::mem::take(&mut waiting) + text;
            }
            last = Some(k);
            continue;
        }
        let before = last;
        // In the middle of an element: with its words. Else into the paragraph's own text there.
        // (What stays as it is takes no words.)
        let last = last.filter(|l| !pieces[*l].2);
        let within = last.filter(|l| next_element(at) == Some(pieces[*l].0));
        let gap = match before {
            _ if all_there => order.len(),
            Some(l) => original
                .iter()
                .position(|e| *e == pieces[l].0)
                .map_or(0, |i| i + 1),
            None => 0,
        };
        let mut passed: Vec<u32> = Vec::new();
        let slot = pieces.iter().position(|p| {
            if p.0 != 0 && passed.last() != Some(&p.0) {
                passed.push(p.0);
            }
            p.0 == 0 && !p.2 && passed.len() == gap
        });
        match (within, slot, last) {
            (Some(l), ..) => texts[l].push_str(text),
            (None, Some(s), _) => texts[s].push_str(text),
            (None, None, Some(l)) => texts[l].push_str(text),
            (None, None, None) => waiting.push_str(text),
        }
    }
    let moved = order != original;
    if moved && order.len() != original.len() {
        // One of them is only a sign that was lost. Fine if the others kept their order.
        let kept: Vec<u32> = original
            .iter()
            .copied()
            .filter(|e| order.contains(e))
            .collect();
        if kept != order {
            return None;
        }
        return Some(Done {
            texts,
            order: None,
            whole: true,
        });
    }
    Some(Done {
        texts,
        order: moved.then_some(order),
        whole: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(list: &[(u32, &str)]) -> Vec<Piece> {
        list.iter()
            .map(|(i, t)| Piece(*i, t.to_string(), false))
            .collect()
    }

    fn done(texts: &[&str], order: Option<&[u32]>) -> Option<Done> {
        Some(Done {
            texts: texts.iter().map(|t| t.to_string()).collect(),
            order: order.map(<[u32]>::to_vec),
            whole: true,
        })
    }

    #[test]
    fn links_keep_their_place() {
        let pieces = p(&[(0, "Der Zug nach "), (1, "München"), (0, " fällt aus.")]);
        assert_eq!(
            encode(&pieces, Tags::Numbered),
            "Der Zug nach <x1>München</x1> fällt aus."
        );
        assert_eq!(
            arrange(
                "The train to <x1>Munich</x1> is cancelled.",
                &pieces,
                Tags::Numbered,
                None
            ),
            done(&["The train to ", "Munich", " is cancelled."], None)
        );
        assert_eq!(
            arrange("The train is cancelled.", &pieces, Tags::Numbered, None),
            None,
            "a lost link"
        );
        // Text where the original has none goes beside the link, not away.
        let two = p(&[(1, "Hallo"), (2, "Welt")]);
        assert_eq!(
            arrange(
                "<x0>Hello</x0>, <x1>world</x1>!",
                &two,
                Tags::Numbered,
                None
            ),
            done(&["Hello, ", "world!"], None)
        );
        assert_eq!(
            arrange(
                "Oh, <x0>hello</x0> <x1>world</x1>",
                &two,
                Tags::Numbered,
                None
            ),
            done(&["Oh, hello ", "world"], None)
        );
        assert_eq!(
            arrange("Good day", &p(&[(0, "Guten Tag")]), Tags::Html, None),
            done(&["Good day"], None)
        );
    }

    #[test]
    fn links_can_change_places() {
        let pieces = p(&[(1, "Mietern"), (0, " hilft "), (2, "das Amt"), (0, ".")]);
        assert_eq!(
            arrange(
                "<i id=\"2\">The office</i> helps <i id=\"0\">tenants</i>.",
                &pieces,
                Tags::Html,
                None
            ),
            done(&["tenants", " helps ", "The office", "."], Some(&[2, 1]))
        );
    }

    #[test]
    fn a_split_link_stays_one_link() {
        let pieces = p(&[(0, "doch wächst der "), (1, "Widerstand dagegen"), (0, ".")]);
        assert_eq!(
            arrange(
                "but <i id=\"1\">in</i> many places <i id=\"1\">there</i> is <i id=\"1\">resistance</i> <i id=\"1\">to it</i>.",
                &pieces,
                Tags::Html,
                None
            ),
            done(
                &["but in many places there is ", "resistance to it", "."],
                None
            )
        );
        // Bold words in a link: two pieces of one element.
        let nested = p(&[(1, "Mün"), (1, "chen"), (0, " heute")]);
        assert_eq!(
            arrange(
                "<x1>Mun</x1><x0>ich</x0> today",
                &nested,
                Tags::Numbered,
                None
            ),
            None,
            "the pieces of one element can't change places"
        );
        assert_eq!(
            arrange(
                "<x0>Mun</x0>-<x1>ich</x1> today",
                &nested,
                Tags::Numbered,
                None
            ),
            done(&["Mun-", "ich", " today"], None)
        );
    }

    #[test]
    fn text_is_never_taken_for_a_tag() {
        let pieces = p(&[(0, "a < b & c "), (1, "<i id=\"9\">")]);
        let sent = encode(&pieces, Tags::Html);
        assert_eq!(sent, "a &lt; b &amp; c <i id=\"1\">&lt;i id=\"9\"&gt;</i>");
        assert_eq!(
            arrange(&sent, &pieces, Tags::Html, None),
            done(&["a < b & c ", "<i id=\"9\">"], None)
        );
        assert_eq!(unescape("&amp;lt;"), "&lt;", "only once");
        for bad in ["<x1><x0>a</x0></x1>", "<x1>a", "<x7>a</x7>", "a</x1>"] {
            assert_eq!(arrange(bad, &pieces, Tags::Numbered, None), None, "{bad}");
        }
        assert_eq!(
            arrange("1 < 2 <x1>so</x1>", &pieces, Tags::Numbered, None),
            done(&["1 < 2 ", "so"], None)
        );
    }

    #[test]
    fn a_lost_sign_is_no_reason_to_start_over() {
        let pieces = p(&[(1, "→"), (0, " mehr "), (2, "lesen")]);
        assert_eq!(
            arrange("<x2>Read</x2> more", &pieces, Tags::Numbered, None),
            done(&["→", "", "Read more"], None)
        );
    }

    #[test]
    fn numbers_and_signs_with_tags_of_their_own() {
        // The first sentence of an article, as the translator answered it.
        let mut pieces = p(&[
            (1, "Heidelberg"),
            (0, " "),
            (2, "["),
            (3, "ˈhaɪdl"),
            (4, "]"),
            (0, " "),
            (5, "ⓘ"),
            (0, " ist eine "),
            (6, "Großstadt"),
            (0, " mit "),
            (7, "156.092"),
            (0, " Einwohnern ("),
            (8, "31."),
            (0, " "),
            (9, "Dezember 2025"),
            (0, ")."),
        ]);
        for sign in [2, 4, 6] {
            pieces[sign].2 = true;
        }
        let answer = "<x0>Heidelberg</x0> <x4>[</x4><x3>ˈhaɪdl</x3><x2>]</x2> <x6>i</x6> is a <x8>city</x8> with <x10>a</x10> population <x10>of 156,092</x10> <x12></x12>(<x14>31 December 2025</x14>).";
        let done = arrange(answer, &pieces, Tags::Numbered, None).unwrap();
        assert_eq!(
            done.texts.concat(),
            "Heidelberg [ˈhaɪdl] ⓘ is a city with a population of 156,092 (31 December 2025)."
        );
        assert_eq!((done.order, done.whole), (None, true));

        let chars = |t: &str| t.chars().collect::<Vec<_>>();
        let find = |t: &str, n: &str| find_number(&chars(t), n, &|_| true);
        assert_eq!(find("of 156,092 people", "156.092"), Some((3, 10)));
        assert_eq!(find("in 1931 and 31 more", "31."), Some((12, 14)));
        assert_eq!(find("in 1931", "31"), None);
        assert_eq!(find("12 and 3", "123"), None);
        assert_eq!(find("none", "→"), None);
    }

    #[test]
    fn a_footnote_cut_in_two_by_the_tags_is_put_together() {
        let mut pieces = p(&[
            (0, "Die Gemeinde „Dreifaltigkeit“"),
            (1, "[30]"),
            (0, " wächst."),
        ]);
        pieces[1].2 = true;
        assert_eq!(
            arrange(
                "<x1>The</x1> community “<x1>Trinity”[30</x1>] grows.",
                &pieces,
                Tags::Numbered,
                None
            ),
            done(&["The community “Trinity”", "[30]", " grows."], None)
        );
    }

    #[test]
    fn a_link_takes_the_word_after_its_empty_tag() {
        let pieces = p(&[(0, "Ein "), (1, "Bildstock"), (0, " aus Holz.")]);
        let alone = ["".to_string(), "Picture stick".into(), "".into()];
        let answer = "A <x1></x1>figurine made of wood.";
        assert_eq!(arrange(answer, &pieces, Tags::Numbered, None), None);
        assert_eq!(
            arrange(answer, &pieces, Tags::Numbered, Some(&alone)),
            done(&["A ", "figurine", " made of wood."], None)
        );
        let nowhere = "It is made of wood.<x1></x1>";
        assert_eq!(
            arrange(nowhere, &pieces, Tags::Numbered, Some(&alone)),
            None
        );
    }

    #[test]
    fn a_link_gets_its_word_back_from_its_neighbour() {
        let pieces = p(&[
            (0, "Kurfürst "),
            (1, "Maximilian"),
            (0, " "),
            (2, "von Bayern"),
            (0, "."),
        ]);
        assert_eq!(
            arrange(
                "Elector <x1></x1><x3>Maximilian of Bavaria</x3>.",
                &pieces,
                Tags::Numbered,
                None
            ),
            done(&["Elector ", "Maximilian", "", " of Bavaria", "."], None)
        );
    }

    #[test]
    fn a_lost_link_is_found_by_most_of_its_words() {
        let pieces = p(&[
            (0, "Er sah die "),
            (1, "Alte Brücke Heidelberg"),
            (0, " gern."),
        ]);
        let alone = ["".to_string(), "Old Bridge Heidelberg".into(), "".into()];
        assert_eq!(
            arrange(
                "He liked the old bridge<x1></x1> a lot.",
                &pieces,
                Tags::Numbered,
                Some(&alone)
            ),
            done(&["He liked the ", "old bridge", " a lot."], None)
        );
    }

    #[test]
    fn code_in_a_sentence_keeps_only_itself() {
        let mut pieces = p(&[(0, "Mit dem Befehl "), (1, "git push"), (0, " geht es.")]);
        pieces[1].2 = true;
        assert_eq!(
            arrange(
                "With the <x1>git push command</x1> it works.",
                &pieces,
                Tags::Numbered,
                None
            ),
            done(&["With the ", "git push", " command it works."], None)
        );
        assert_eq!(
            arrange(
                "With <x1>Git pushing</x1> it works.",
                &pieces,
                Tags::Numbered,
                None
            ),
            None
        );
    }

    #[test]
    fn footnotes_stay_whatever_happens_to_their_tags() {
        let mut pieces = p(&[(1, "Sittiche"), (2, "[3]"), (3, "[4]"), (0, " leben hier.")]);
        pieces[1].2 = true;
        pieces[2].2 = true;
        for answer in [
            "<x0>Parakeets</x0><x1>[3]</x1><x2>[4]</x2> live here.",
            "<x0>Parakeets</x0><x1></x1><x2>[3][4]</x2> live here.",
            "<x0>Parakeets</x0>[3][4] live here.",
        ] {
            assert_eq!(
                arrange(answer, &pieces, Tags::Numbered, None),
                done(&["Parakeets", "[3]", "[4]", " live here."], None),
                "{answer}"
            );
        }
    }

    #[test]
    fn a_link_that_lost_its_tag_is_found_by_its_words() {
        let pieces = p(&[(0, "Der Zug nach "), (1, "Köln"), (0, " fährt.")]);
        let answer = "The train to <x1></x1>Cologne runs.";
        assert_eq!(arrange(answer, &pieces, Tags::Numbered, None), None);
        let alone = ["".to_string(), "Cologne".into(), "".into()];
        assert_eq!(
            arrange(answer, &pieces, Tags::Numbered, Some(&alone)),
            done(&["The train to ", "Cologne", " runs."], None)
        );
        assert_eq!(
            find_like("the Wittelsbach dynasty", "Wittelsbacher"),
            Some((4, 15))
        );
        assert_eq!(
            find_like("in the ÖSTERREICH house", "Österreich"),
            Some((7, 18))
        );
        assert_eq!(find_like("a catalogue", "cat"), None, "only whole words");
        assert_eq!(find_like("x", ""), None);
    }
}

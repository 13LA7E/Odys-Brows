//! One ordinary MP4 out of the pieces of a film, without making picture or sound anew. Pieces that are
//! parts of an MP4 already are only put in order here: what describes them is copied as it is, so nothing
//! of the many kinds of picture and sound has to be understood (the phone's `Fragments.kt`). Transport
//! streams are taken apart in `ts.rs` and written by the same [`write`].

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};

/// Words for the person.
pub(crate) type Res<T> = Result<T, String>;
/// Whether to go on.
pub(crate) type Go<'a> = &'a dyn Fn() -> bool;

pub(crate) const NO: &str = "This video can’t be saved";
pub(crate) const PROTECTED: &str = "This video is copy-protected and can’t be saved";
pub(crate) const STOPPED: &str = "stopped";
/// Of the whole film; each track keeps its own clock.
const SCALE: i64 = 1000;
/// Seconds. Where an insertion begins or ends, a site's clock can jump, or begin again.
pub(crate) const JUMP: i64 = 10;
/// More pictures than this in one piece are no film (a day at 60 a second has 5 million).
const MOST: usize = 5_000_000;

pub(crate) fn broken<T>() -> Res<T> {
    Err("The site sent a damaged piece of this video".into())
}
pub(crate) fn say(e: std::io::Error) -> String {
    format!("The file could not be saved: {e}")
}

/// Pieces of a track that lie behind each other in one file.
pub(crate) struct Run {
    pub file: usize,
    pub from: u64,
    pub size: u64,
    pub samples: u32,
    /// Counted from 1.
    pub described: u32,
    pub seconds: f64,
}

pub(crate) struct Track {
    /// A whole `trak` box without its name and length.
    pub head: Vec<u8>,
    pub scale: i64,
    pub described: Vec<Vec<u8>>,
    pub long: Vec<i32>,
    pub size: Vec<i32>,
    pub shift: Vec<i32>,
    pub keys: Vec<i32>,
    pub runs: Vec<Run>,
    pub begin: Option<i64>,
    pub end: i64,
    pub add: i64,
    pub skip: i64,
}

impl Track {
    pub fn new(head: Vec<u8>, scale: i64) -> Self {
        Self {
            head,
            scale,
            described: Vec::new(),
            long: Vec::new(),
            size: Vec::new(),
            shift: Vec::new(),
            keys: Vec::new(),
            runs: Vec::new(),
            begin: None,
            end: 0,
            add: 0,
            skip: 0,
        }
    }

    /// What follows begins at `time`. A gap belongs to the picture before it; where two lie over each
    /// other, the one before gets shorter.
    pub fn goes_on_at(&mut self, time: i64) {
        if let Some(last) = self.long.last_mut() {
            let now = (i64::from(*last) + time - self.end).clamp(0, i64::from(i32::MAX)) as i32;
            self.end += i64::from(now - *last);
            *last = now;
        }
    }

    /// Some writers don't know how long the last picture lasts and say nothing; then it is as long as
    /// the one before it.
    pub fn last(&mut self) {
        if let [.., before, last @ 0] = self.long[..] {
            debug_assert_eq!(last, 0);
            *self.long.last_mut().expect("there are two") = before;
            self.end += i64::from(before);
        }
    }

    /// How long something is to be seen: pictures out of their order can be shown later than the last
    /// of them is stored.
    fn seen(&self) -> i64 {
        let (mut at, mut most) = (0i64, 0i64);
        for (long, shift) in self.long.iter().zip(&self.shift) {
            most = most.max(at + i64::from(*shift) + i64::from(*long));
            at += i64::from(*long);
        }
        most
    }
}

fn int(b: &[u8], i: usize) -> Res<i32> {
    match b.get(i..i.saturating_add(4)) {
        Some(x) => Ok(i32::from_be_bytes(x.try_into().expect("four"))),
        None => broken(),
    }
}
fn uint(b: &[u8], i: usize) -> Res<i64> {
    Ok(i64::from(int(b, i)? as u32))
}
fn long(b: &[u8], i: usize) -> Res<i64> {
    match b.get(i..i.saturating_add(8)) {
        Some(x) => Ok(i64::from_be_bytes(x.try_into().expect("eight"))),
        None => broken(),
    }
}
fn byte(b: &[u8], i: usize) -> Res<u8> {
    b.get(i).copied().map_or_else(broken, Ok)
}

/// What is in a box lies in `from..to`.
#[derive(Clone, Copy)]
struct Part {
    kind: [u8; 4],
    from: usize,
    to: usize,
}

fn boxes(b: &[u8], from: usize, to: usize) -> Res<Vec<Part>> {
    let (mut out, mut i) = (Vec::new(), from);
    if to > b.len() {
        return broken();
    }
    while i + 8 <= to {
        let first = int(b, i)?;
        let wide = first == 1;
        let n = match first {
            1 => long(b, i + 8)?,
            0 => (to - i) as i64,
            _ => uint(b, i)?,
        };
        let head = if wide { 16 } else { 8 };
        if n < head as i64 || n > (to - i) as i64 {
            return broken();
        }
        out.push(Part {
            kind: b[i + 4..i + 8].try_into().expect("four"),
            from: i + head,
            to: i + n as usize,
        });
        i += n as usize;
    }
    Ok(out)
}
fn find(l: &[Part], kind: &[u8; 4]) -> Option<Part> {
    l.iter().find(|p| &p.kind == kind).copied()
}
fn one(l: &[Part], kind: &[u8; 4]) -> Res<Part> {
    find(l, kind).map_or_else(broken, Ok)
}
fn inside(b: &[u8], p: Part) -> Res<Vec<Part>> {
    boxes(b, p.from, p.to)
}
fn whole(b: &[u8], p: Part) -> Vec<u8> {
    bx(&p.kind, &[&b[p.from..p.to]])
}

pub(crate) fn bx(kind: &[u8; 4], parts: &[&[u8]]) -> Vec<u8> {
    let n = 8 + parts.iter().map(|p| p.len()).sum::<usize>();
    let mut out = Vec::with_capacity(n);
    out.extend((n as u32).to_be_bytes());
    out.extend(kind);
    for p in parts {
        out.extend(*p);
    }
    out
}
/// Numbers of 32 bits, one after the other.
pub(crate) fn row(n: &[i32]) -> Vec<u8> {
    n.iter().flat_map(|x| x.to_be_bytes()).collect()
}
/// A box that begins with its version and a row of numbers of 32 bits.
pub(crate) fn table(kind: &[u8; 4], version: i32, n: &[i32], rest: &[i32]) -> Vec<u8> {
    bx(kind, &[&row(&[version << 24]), &row(n), &row(rest)])
}

/// Whether a file begins as an MP4, or a part of one.
pub(crate) fn is_one(f: &mut File) -> bool {
    let mut b = [0; 8];
    f.seek(SeekFrom::Start(0)).is_ok()
        && f.read_exact(&mut b).is_ok()
        && [
            b"ftyp", b"styp", b"moov", b"moof", b"sidx", b"emsg", b"free", b"prft",
        ]
        .contains(&&[b[4], b[5], b[6], b[7]])
}

/// What a head says about one track of its file.
struct Head {
    track: usize,
    scale: i64,
    /// How many descriptions of the track come before those of this head.
    described: usize,
    kind: i32,
    long: i32,
    size: i32,
    flags: i32,
}

pub(crate) type Tracks = Vec<([u8; 4], Track)>;

/// Adds the tracks of a file of parts of an MP4. A kind that an earlier file had already is left out.
pub(crate) fn fragments(number: usize, f: &mut File, tracks: &mut Tracks, go: Go) -> Res<()> {
    let end = f.metadata().map_err(say)?.len();
    let had: HashSet<[u8; 4]> = tracks.iter().map(|t| t.0).collect();
    let (mut heads, mut at) = (HashMap::new(), 0u64);
    while at + 8 <= end {
        if !go() {
            return Err(STOPPED.into());
        }
        let mut b = [0u8; 16];
        let n = 16.min((end - at) as usize);
        f.seek(SeekFrom::Start(at)).map_err(say)?;
        f.read_exact(&mut b[..n]).map_err(say)?;
        let (begin, n) = match int(&b, 0)? {
            1 => (at + 16, long(&b, 8)? as u64),
            0 => (at + 8, end - at),
            _ => (at + 8, uint(&b, 0)? as u64),
        };
        if n < begin - at || n > end - at {
            return broken();
        }
        let kind = &b[4..8];
        if kind == b"moov" || kind == b"moof" {
            let size = at + n - begin;
            if size > 64_000_000 {
                return broken();
            }
            let mut inner = vec![0; size as usize];
            f.seek(SeekFrom::Start(begin)).map_err(say)?;
            f.read_exact(&mut inner).map_err(say)?;
            if kind == b"moov" {
                heads = read_heads(&inner, tracks, &had)?;
            } else {
                runs(&inner, at, number, end, &heads, tracks)?;
            }
        }
        at += n;
    }
    Ok(())
}

fn read_heads(b: &[u8], tracks: &mut Tracks, had: &HashSet<[u8; 4]>) -> Res<HashMap<i32, Head>> {
    let top = boxes(b, 0, b.len())?;
    let mut out = HashMap::new();
    let mut usual = HashMap::new();
    if let Some(x) = find(&top, b"mvex") {
        for t in inside(b, x)?.iter().filter(|p| &p.kind == b"trex") {
            usual.insert(int(b, t.from + 4)?, t.from);
        }
    }
    let mut taken = HashSet::new();
    for t in top.iter().filter(|p| &p.kind == b"trak") {
        let trak = inside(b, *t)?;
        let mdia = inside(b, one(&trak, b"mdia")?)?;
        let hdlr = one(&mdia, b"hdlr")?;
        let Some(Ok(kind)) = b
            .get(hdlr.from + 8..hdlr.from + 12)
            .map(<[u8; 4]>::try_from)
        else {
            return broken();
        };
        // One picture and one sound. The file with the sound alone comes second and adds no picture.
        if (&kind != b"vide" && &kind != b"soun") || had.contains(&kind) || !taken.insert(kind) {
            continue;
        }
        let stbl = one(&inside(b, one(&mdia, b"minf")?)?, b"stbl")?;
        let stsd = one(&inside(b, stbl)?, b"stsd")?;
        let kinds = boxes(b, stsd.from + 8, stsd.to)?;
        if kinds.is_empty() {
            return broken();
        }
        if kinds
            .iter()
            .any(|k| &k.kind == b"encv" || &k.kind == b"enca")
        {
            return Err(PROTECTED.into());
        }
        let mdhd = one(&mdia, b"mdhd")?;
        let wide = byte(b, mdhd.from)? == 1;
        let clock = uint(b, mdhd.from + if wide { 20 } else { 12 })?;
        if clock <= 0 || clock > i64::from(i32::MAX) {
            return broken();
        }
        let n = match tracks.iter().position(|t| t.0 == kind) {
            Some(n) => n,
            None => {
                let mut track = Track::new(b[t.from..t.to].to_vec(), clock);
                track.skip = skipped(b, &trak)?;
                tracks.push((kind, track));
                tracks.len() - 1
            }
        };
        let track = &mut tracks[n].1;
        let described = track.described.len();
        track.described.extend(kinds.iter().map(|k| whole(b, *k)));
        let tkhd = one(&trak, b"tkhd")?;
        let wide = byte(b, tkhd.from)? == 1;
        let id = int(b, tkhd.from + if wide { 20 } else { 12 })?;
        let x = usual.get(&id);
        let of = |i: usize, or: i32| x.map_or(Ok(or), |x| int(b, x + i));
        out.insert(
            id,
            Head {
                track: n,
                scale: clock,
                described,
                kind: of(8, 1)?,
                long: of(12, 0)?,
                size: of(16, 0)?,
                flags: of(20, 0)?,
            },
        );
    }
    Ok(out)
}

/// How much of the track's beginning is not shown, in its own clock: what a sound needs to get going,
/// or the picture's order.
fn skipped(b: &[u8], trak: &[Part]) -> Res<i64> {
    let Some(edts) = find(trak, b"edts") else {
        return Ok(0);
    };
    let Some(e) = find(&inside(b, edts)?, b"elst") else {
        return Ok(0);
    };
    let wide = byte(b, e.from)? == 1;
    let each = if wide { 20 } else { 12 };
    for i in 0..uint(b, e.from + 4)? as usize {
        let at = e.from + 8 + i * each;
        if at + each > e.to {
            break;
        }
        let m = if wide {
            long(b, at + 8)?
        } else {
            i64::from(int(b, at + 4)?)
        };
        if m >= 0 {
            return Ok(m);
        }
    }
    Ok(0)
}

fn runs(
    b: &[u8],
    start: u64,
    file: usize,
    end: u64,
    heads: &HashMap<i32, Head>,
    tracks: &mut Tracks,
) -> Res<()> {
    // What has no place of its own lies behind the one before it.
    let mut next = start as i64 + 8 + b.len() as i64 + 8;
    for f in boxes(b, 0, b.len())?.iter().filter(|p| &p.kind == b"traf") {
        let traf = inside(b, *f)?;
        let tf = one(&traf, b"tfhd")?;
        let marks = int(b, tf.from)?;
        let h = heads.get(&int(b, tf.from + 4)?);
        // Counted from the beginning of a file we don't have: it is where this box is.
        let mut i = tf.from + 8 + if marks & 1 != 0 { 8 } else { 0 };
        let mut given = |on: bool, or: i32| -> Res<i32> {
            if !on {
                return Ok(or);
            }
            i += 4;
            int(b, i - 4)
        };
        let kind = given(marks & 2 != 0, h.map_or(1, |h| h.kind))? - 1;
        let usual_long = given(marks & 8 != 0, h.map_or(0, |h| h.long))?;
        let usual_size = given(marks & 16 != 0, h.map_or(0, |h| h.size))?;
        let usual_flags = given(marks & 32 != 0, h.map_or(0, |h| h.flags))?;
        let mut t = h.map(|h| &mut tracks[h.track].1);
        let scales = h.zip(t.as_ref()).map(|(h, t)| (h.scale, t.scale));
        let own = |x: i64| match scales {
            Some((from, to)) if from != to => x / from * to + x % from * to / from,
            _ => x,
        };
        if let Some(t) = &mut t {
            let said = match find(&traf, b"tfdt") {
                Some(p) if byte(b, p.from)? == 1 => Some(own(long(b, p.from + 4)?.max(0))),
                Some(p) => Some(own(uint(b, p.from + 4)?)),
                None => None,
            };
            if t.begin.is_none() {
                t.begin = Some(said.unwrap_or(0));
                t.end = said.unwrap_or(0);
            }
            let mut time = said.unwrap_or(t.end - t.add).saturating_add(t.add);
            if time - t.end > JUMP * t.scale || t.end - time > t.scale / 2 {
                t.last();
                t.add += t.end - time;
                time = t.end;
            }
            t.goes_on_at(time);
        }
        for r in traf.iter().filter(|p| &p.kind == b"trun") {
            let m = int(b, r.from)?;
            let n = uint(b, r.from + 4)? as usize;
            let mut i = r.from + 8;
            let each = (m & 0xF00).count_ones() as usize * 4;
            if n > MOST || n * each > r.to.saturating_sub(i) {
                return broken();
            }
            if m & 1 != 0 {
                next = start as i64 + i64::from(int(b, i)?);
                i += 4;
            }
            let first = if m & 4 != 0 {
                i += 4;
                Some(int(b, i - 4)?)
            } else {
                None
            };
            let mut num = |mark: i32, or: i32| -> Res<i32> {
                if m & mark == 0 {
                    return Ok(or);
                }
                i += 4;
                int(b, i - 4)
            };
            let begin = t.as_ref().map_or(0, |t| t.end);
            let mut all = 0i64;
            for k in 0..n {
                let l = num(0x100, usual_long)?;
                let s = num(0x200, usual_size)?;
                let g = num(0x400, usual_flags)?;
                let c = num(0x800, 0)?;
                if l < 0 || s < 0 {
                    return broken();
                }
                all += i64::from(s);
                if let Some(t) = &mut t {
                    let o = own(i64::from(l)) as i32;
                    t.long.push(o);
                    t.size.push(s);
                    t.shift.push(own(i64::from(c)) as i32);
                    if first.filter(|_| k == 0).unwrap_or(g) & 0x10000 == 0 {
                        t.keys.push(t.size.len() as i32);
                    }
                    t.end += i64::from(o);
                }
            }
            if next < 0 || next + all > end as i64 {
                return broken();
            }
            if let (Some(t), Some(h)) = (&mut t, h)
                && n > 0
            {
                if t.size.len() > MOST {
                    return broken();
                }
                let most = (t.described.len() - 1 - h.described) as i32;
                let described = h.described as u32 + kind.clamp(0, most) as u32 + 1;
                let seconds = begin as f64 / t.scale as f64;
                t.runs.push(Run {
                    file,
                    from: next as u64,
                    size: all as u64,
                    samples: n as u32,
                    described,
                    seconds,
                });
            }
            next += all;
        }
    }
    Ok(())
}

/// Writes the film: first what the tracks are made of, the earliest first, then what describes them.
pub(crate) fn write(mut tracks: Tracks, files: &mut [File], to: &mut File, go: Go) -> Res<()> {
    tracks.retain(|t| !t.1.runs.is_empty());
    let mut tracks: Vec<Track> = tracks.into_iter().map(|t| t.1).collect();
    if tracks.is_empty() {
        return Err(NO.into());
    }
    tracks.iter_mut().for_each(Track::last);
    to.set_len(0).map_err(say)?;
    to.seek(SeekFrom::Start(0)).map_err(say)?;
    let ftyp = bx(b"ftyp", &[b"isom", &[0, 0, 2, 0], b"isomiso2mp41"]);
    to.write_all(&ftyp).map_err(say)?;
    let all: u64 = tracks.iter().flat_map(|t| &t.runs).map(|r| r.size).sum();
    let mut head = row(&[1]);
    head.extend(b"mdat");
    head.extend((16 + all).to_be_bytes());
    to.write_all(&head).map_err(say)?;
    let mut at = (ftyp.len() + head.len()) as u64;
    // So that picture and sound lie beside each other.
    let mut order: Vec<(usize, usize)> = tracks
        .iter()
        .enumerate()
        .flat_map(|(t, track)| (0..track.runs.len()).map(move |r| (t, r)))
        .collect();
    order.sort_by(|a, b| {
        let of = |x: &(usize, usize)| tracks[x.0].runs[x.1].seconds;
        of(a).total_cmp(&of(b))
    });
    let mut places: Vec<Vec<u64>> = tracks.iter().map(|t| vec![0; t.runs.len()]).collect();
    for (t, r) in order {
        if !go() {
            return Err(STOPPED.into());
        }
        let run = &tracks[t].runs[r];
        places[t][r] = at;
        let from = &mut files[run.file];
        from.seek(SeekFrom::Start(run.from)).map_err(say)?;
        if std::io::copy(&mut from.take(run.size), to).map_err(say)? != run.size {
            return broken();
        }
        at += run.size;
    }
    // What the site's clock showed at the beginning counts only between the tracks.
    let begin = |t: &Track| t.begin.unwrap_or(0) - t.skip;
    let base = tracks.iter().map(|t| begin(t) * SCALE / t.scale).min();
    let base = base.unwrap_or(0).max(0);
    let mut most = 0;
    let mut traks = Vec::new();
    for (n, t) in tracks.iter().enumerate() {
        let h = &t.head[..];
        let trak = boxes(h, 0, h.len())?;
        let mdia = inside(h, one(&trak, b"mdia")?)?;
        let minf = inside(h, one(&mdia, b"minf")?)?;
        let late = (begin(t) * SCALE / t.scale - base).max(0);
        let media = t.end - t.begin.unwrap_or(0);
        let skip = (t.skip - t.begin.unwrap_or(0)).clamp(0, media);
        let shown = ((t.seen() - skip) * SCALE + t.scale - 1) / t.scale;
        most = most.max(late + shown);
        // Layer, sound, turning, size.
        let tkhd = one(&trak, b"tkhd")?;
        let wide = byte(h, tkhd.from)? == 1;
        let Some(rest) = h.get(tkhd.from + if wide { 36 } else { 24 }..tkhd.to) else {
            return broken();
        };
        let mut edits = row(&[1 << 24, if late > 0 { 2 } else { 1 }]);
        if late > 0 {
            edits.extend(late.to_be_bytes());
            edits.extend((-1i64).to_be_bytes());
            edits.extend(row(&[0x10000]));
        }
        edits.extend(shown.to_be_bytes());
        edits.extend(skip.to_be_bytes());
        edits.extend(row(&[0x10000]));
        let mdhd = one(&mdia, b"mdhd")?;
        let Some(words) = mdhd.to.checked_sub(4).and_then(|i| h.get(i..mdhd.to)) else {
            return broken();
        };
        let of = |i: i64| i.to_be_bytes();
        let id = row(&[n as i32 + 1, 0]);
        let tkhd = [&row(&[1 << 24 | 3, 0, 0, 0, 0])[..], &id, &of(late + shown)].concat();
        let clock = [&row(&[1 << 24, 0, 0, 0, 0, t.scale as i32])[..], &of(media)].concat();
        let mut inner: Vec<u8> = Vec::new();
        for p in minf.iter().filter(|p| &p.kind != b"stbl") {
            inner.extend(whole(h, *p));
        }
        inner.extend(samples(t, &places[n]));
        traks.extend(bx(
            b"trak",
            &[
                &bx(b"tkhd", &[&tkhd, rest]),
                &bx(b"edts", &[&bx(b"elst", &[&edits])]),
                &bx(
                    b"mdia",
                    &[
                        &bx(b"mdhd", &[&clock, words]),
                        &whole(h, one(&mdia, b"hdlr")?),
                        &bx(b"minf", &[&inner]),
                    ],
                ),
            ],
        ));
    }
    let mut mvhd = row(&[1 << 24, 0, 0, 0, 0, SCALE as i32]);
    mvhd.extend(most.to_be_bytes());
    mvhd.extend(row(&[0x10000, 0x100 << 16, 0, 0]));
    mvhd.extend(row(&[0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000]));
    mvhd.extend(row(&[0, 0, 0, 0, 0, 0, tracks.len() as i32 + 1]));
    to.write_all(&bx(b"moov", &[&bx(b"mvhd", &[&mvhd]), &traks]))
        .map_err(say)
}

/// The same number many times in a row is written once.
fn rows(x: &[i32]) -> Vec<i32> {
    x.chunk_by(|a, b| a == b)
        .flat_map(|c| [c.len() as i32, c[0]])
        .collect()
}

fn samples(t: &Track, places: &[u64]) -> Vec<u8> {
    let (times, shifts) = (rows(&t.long), rows(&t.shift));
    let (mut chunks, mut was) = (Vec::new(), (0, 0));
    for (i, r) in t.runs.iter().enumerate() {
        if (r.samples, r.described) != was {
            was = (r.samples, r.described);
            chunks.extend([i as i32 + 1, r.samples as i32, r.described as i32]);
        }
    }
    let at: Vec<u8> = places.iter().flat_map(|p| p.to_be_bytes()).collect();
    let mut out = bx(
        b"stsd",
        &[&row(&[0, t.described.len() as i32]), &t.described.concat()],
    );
    out.extend(table(b"stts", 0, &[times.len() as i32 / 2], &times));
    if shifts.len() != 2 || shifts[1] != 0 {
        out.extend(table(b"ctts", 1, &[shifts.len() as i32 / 2], &shifts));
    }
    if t.keys.len() != t.size.len() {
        out.extend(table(b"stss", 0, &[t.keys.len() as i32], &t.keys));
    }
    out.extend(table(b"stsc", 0, &[chunks.len() as i32 / 3], &chunks));
    out.extend(table(b"stsz", 0, &[0, t.size.len() as i32], &t.size));
    out.extend(bx(b"co64", &[&row(&[0, t.runs.len() as i32]), &at]));
    bx(b"stbl", &[&out])
}

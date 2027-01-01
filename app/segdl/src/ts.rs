//! Films in transport streams, as most sites still send them: the picture (H.264) and the sound (AAC) are
//! taken out of their packets, and `mp4.rs` writes them. Android has a reader for this; here it is ours.

use crate::mp4::{
    Go, JUMP, NO, PROTECTED, Res, Run, STOPPED, Track, Tracks, broken, bx, row, say, table,
};
use std::fs::File;
use std::io::{BufReader, Read, Seek, SeekFrom, Write};

/// What is in the stream is neither H.264 nor AAC: it can only be kept as it is.
pub(crate) const OTHER: &str = "other";
const PACKET: usize = 188;
/// The clock of transport streams, in a second.
const CLOCK: i64 = 90_000;
/// So much is collected of a track before it is written.
const ROOM: usize = 1 << 19;

/// Where picture and sound go that are out of their packets.
pub(crate) struct Side<'a> {
    pub file: &'a mut File,
    /// Its number for `mp4::write`.
    pub number: usize,
    pub at: u64,
}

/// A track that is being put together.
struct Making {
    track: Track,
    held: Vec<u8>,
    held_samples: u32,
    held_from: i64,
}
impl Making {
    fn new(head: Vec<u8>, scale: i64) -> Self {
        Self {
            track: Track::new(head, scale),
            held: Vec::new(),
            held_samples: 0,
            held_from: 0,
        }
    }

    /// Another picture or sound, in the clock of the track.
    fn add(&mut self, data: &[u8], long: i64, shift: i64, key: bool, side: &mut Side) -> Res<()> {
        let t = &mut self.track;
        if self.held_samples == 0 {
            self.held_from = t.end;
        }
        t.long.push(long as i32);
        t.size.push(data.len() as i32);
        t.shift.push(shift as i32);
        if key {
            t.keys.push(t.size.len() as i32);
        }
        t.end += long;
        self.held.extend(data);
        self.held_samples += 1;
        if self.held.len() >= ROOM {
            self.flush(side)?;
        }
        Ok(())
    }

    fn flush(&mut self, side: &mut Side) -> Res<()> {
        if self.held_samples > 0 {
            side.file.write_all(&self.held).map_err(say)?;
            self.track.runs.push(Run {
                file: side.number,
                from: side.at,
                size: self.held.len() as u64,
                samples: self.held_samples,
                described: self.track.described.len() as u32,
                seconds: self.held_from as f64 / self.track.scale as f64,
            });
            side.at += self.held.len() as u64;
            self.held.clear();
            self.held_samples = 0;
        }
        Ok(())
    }

    /// What comes now looks different: the sound or the size of an insertion.
    fn described_as(&mut self, entry: Vec<u8>, side: &mut Side) -> Res<()> {
        self.flush(side)?;
        // Coming back from an insertion to what was before it, the last one counts.
        self.track.described.push(entry);
        Ok(())
    }
}

/// A `trak` box for a track that had none.
fn head(kind: &[u8; 4], wide: u32, high: u32, media: &[u8]) -> Vec<u8> {
    let sound = kind == b"soun";
    let mut tkhd = row(&[
        3,
        0,
        0,
        1,
        0,
        0,
        0,
        0,
        0,
        if sound { 0x100 << 16 } else { 0 },
    ]);
    tkhd.extend(row(&[0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000]));
    tkhd.extend(row(&[(wide << 16) as i32, (high << 16) as i32]));
    let mut hdlr = row(&[0, 0]);
    hdlr.extend(kind);
    hdlr.extend(row(&[0, 0, 0]));
    hdlr.push(0);
    let dref = table(b"dref", 0, &[1], &[]);
    let dref = [&dref[8..], &table(b"url ", 0, &[], &[])].concat();
    // "url " says with its last bit that everything is in this file.
    let dref = [&dref[..dref.len() - 4], &row(&[1])].concat();
    [
        bx(b"tkhd", &[&tkhd]),
        bx(
            b"mdia",
            &[
                &bx(b"mdhd", &[&row(&[0, 0, 0, 1, 0, 0x55C4 << 16])]),
                &bx(b"hdlr", &[&hdlr]),
                &bx(b"minf", &[media, &bx(b"dinf", &[&bx(b"dref", &[&dref])])]),
            ],
        ),
    ]
    .concat()
}

// --- The picture ---

/// Reads single bits, and the numbers H.264 writes with as few of them as it can.
struct Bits<'a>(&'a [u8], usize);
impl Bits<'_> {
    fn bit(&mut self) -> Option<u32> {
        let b = self.0.get(self.1 / 8)? >> (7 - self.1 % 8) & 1;
        self.1 += 1;
        Some(b.into())
    }
    fn take(&mut self, n: usize) -> Option<u32> {
        (0..n).try_fold(0, |a, _| Some(a << 1 | self.bit()?))
    }
    fn ue(&mut self) -> Option<u32> {
        let mut zeros = 0;
        while self.bit()? == 0 {
            zeros += 1;
            if zeros > 31 {
                return None;
            }
        }
        Some((1u32 << zeros).wrapping_add(self.take(zeros)?) - 1)
    }
    fn se(&mut self) -> Option<i32> {
        let n = self.ue()?;
        Some(if n % 2 == 1 {
            n.div_ceil(2) as i32
        } else {
            -((n / 2) as i32)
        })
    }
}

/// How wide and high the picture is, out of its description (H.264, 7.3.2.1.1).
fn picture_size(sps: &[u8]) -> Option<(u32, u32)> {
    // Three bytes that could be taken for a beginning have another one among them.
    let mut plain = Vec::with_capacity(sps.len());
    for &b in sps.get(1..)? {
        plain.push(b);
        if plain.ends_with(&[0, 0, 3]) {
            plain.pop();
        }
    }
    let mut b = Bits(&plain, 0);
    let profile = b.take(8)?;
    b.take(16)?;
    b.ue()?;
    let (mut chroma, mut planes) = (1, 0);
    if [100, 110, 122, 244, 44, 83, 86, 118, 128, 138, 139, 134, 135].contains(&profile) {
        chroma = b.ue()?;
        if chroma == 3 {
            planes = b.bit()?;
        }
        b.ue()?;
        b.ue()?;
        b.bit()?;
        if b.bit()? == 1 {
            for i in 0..if chroma == 3 { 12 } else { 8 } {
                if b.bit()? == 1 {
                    let (mut last, mut next) = (8i32, 8i32);
                    for _ in 0..if i < 6 { 16 } else { 64 } {
                        if next != 0 {
                            next = last.wrapping_add(b.se()?).rem_euclid(256);
                        }
                        last = if next == 0 { last } else { next };
                    }
                }
            }
        }
    }
    b.ue()?;
    match b.ue()? {
        0 => {
            b.ue()?;
        }
        1 => {
            b.bit()?;
            b.se()?;
            b.se()?;
            for _ in 0..b.ue()?.min(255) {
                b.se()?;
            }
        }
        _ => {}
    }
    b.ue()?;
    b.bit()?;
    let (wide, high) = (b.ue()?.checked_add(1)?, b.ue()?.checked_add(1)?);
    let frames = b.bit()?;
    if frames == 0 {
        b.bit()?;
    }
    b.bit()?;
    let (mut w, mut h) = (wide.checked_mul(16)?, high.checked_mul(16 * (2 - frames))?);
    if b.bit()? == 1 {
        let (x, y) = match (chroma, planes) {
            (1, _) => (2, 2),
            (2, _) => (2, 1),
            _ => (1, 1),
        };
        let y = y * (2 - frames);
        let (l, r, t, u) = (b.ue()?, b.ue()?, b.ue()?, b.ue()?);
        w = w.checked_sub(l.checked_add(r)?.checked_mul(x)?)?;
        h = h.checked_sub(t.checked_add(u)?.checked_mul(y)?)?;
    }
    (w > 0 && h > 0 && w <= 16_384 && h <= 16_384).then_some((w, h))
}

/// The units between the beginnings 00 00 01 and 00 00 00 01.
fn units(b: &[u8]) -> Vec<&[u8]> {
    let (mut out, mut from, mut i) = (Vec::new(), None, 0);
    while i + 3 <= b.len() {
        if b[i + 2] > 1 {
            i += 3;
        } else if b[i..i + 3] == [0, 0, 1] {
            if let Some(f) = from {
                out.push(&b[f..i]);
            }
            i += 3;
            from = Some(i);
        } else {
            i += 1;
        }
    }
    if let Some(f) = from {
        out.push(&b[f..]);
    }
    for u in &mut out {
        while let [rest @ .., 0] = u {
            *u = rest;
        }
    }
    out.retain(|u| !u.is_empty());
    out
}

fn avc(sps: &[u8], pps: &[u8]) -> Res<(Vec<u8>, (u32, u32))> {
    let Some((w, h)) = picture_size(sps) else {
        return broken();
    };
    if sps.len() < 4 || sps.len() > 65_535 || pps.len() > 65_535 {
        return broken();
    }
    let long = |x: &[u8]| (x.len() as u16).to_be_bytes();
    let conf = [
        &[1, sps[1], sps[2], sps[3], 0xFF, 0xE1][..],
        &long(sps),
        sps,
        &[1],
        &long(pps),
        pps,
    ]
    .concat();
    let size = ((w << 16) | h) as i32;
    let mut e = row(&[0, 1, 0, 0, 0, 0, size, 0x48_0000, 0x48_0000, 0]);
    e.extend([0, 1]);
    e.extend([0; 32]);
    e.extend([0, 0x18, 0xFF, 0xFF]);
    Ok((bx(b"avc1", &[&e, &bx(b"avcC", &[&conf])]), (w, h)))
}

#[derive(Default)]
struct Picture {
    made: Option<Making>,
    sps: Vec<u8>,
    pps: Vec<u8>,
    /// What the pictures so far are described with.
    used: (Vec<u8>, Vec<u8>),
}
impl Picture {
    fn take(&mut self, data: &[u8], pts: i64, dts: i64, side: &mut Side) -> Res<()> {
        let (mut out, mut key) = (Vec::with_capacity(data.len() + 16), false);
        for u in units(data) {
            match u[0] & 31 {
                7 => self.sps = u.to_vec(),
                8 => self.pps = u.to_vec(),
                // Where a picture begins; an MP4 knows that by itself.
                9 | 12 => {}
                k => {
                    key |= k == 5;
                    out.extend((u.len() as u32).to_be_bytes());
                    out.extend(u);
                }
            }
        }
        // Nothing can be seen before the first description.
        if out.is_empty() || self.sps.is_empty() || self.pps.is_empty() {
            return Ok(());
        }
        if self.used.0 != self.sps || self.used.1 != self.pps {
            let (entry, (w, h)) = avc(&self.sps, &self.pps)?;
            let made = self.made.get_or_insert_with(|| {
                let media = table(b"vmhd", 0, &[0, 0], &[]);
                let media = [&media[..11], &[1], &media[12..]].concat();
                Making::new(head(b"vide", w, h, &media), CLOCK)
            });
            made.described_as(entry, side)?;
            self.used = (self.sps.clone(), self.pps.clone());
        }
        let Some(made) = &mut self.made else {
            return Ok(());
        };
        let t = &mut made.track;
        if t.begin.is_none() {
            t.begin = Some(dts);
            t.end = dts;
        }
        let time = dts + t.add;
        // `end` counts the last picture only until this one says how long it was.
        if time - t.end > JUMP * CLOCK || t.end - time > CLOCK / 2 {
            let usual = t.long.iter().rev().nth(1).copied().unwrap_or(3_000);
            let was = i64::from(t.long.last().copied().unwrap_or(0));
            let next = t.end - was + i64::from(usual);
            t.add += next - time;
            t.goes_on_at(next);
        } else {
            t.goes_on_at(time);
        }
        made.add(&out, 0, pts - dts, key, side)
    }
}

// --- The sound ---

const RATES: [u32; 13] = [
    96_000, 88_200, 64_000, 48_000, 44_100, 32_000, 24_000, 22_050, 16_000, 12_000, 11_025, 8_000,
    7_350,
];

/// The header before every frame of sound: its own length, that of the frame, and what it is.
fn adts(b: &[u8]) -> Option<(usize, usize, [u8; 3])> {
    if b.len() < 7 || b[0] != 0xFF || b[1] & 0xF6 != 0xF0 {
        return None;
    }
    let head = if b[1] & 1 == 1 { 7 } else { 9 };
    let long = usize::from(b[3] & 3) << 11 | usize::from(b[4]) << 3 | usize::from(b[5]) >> 5;
    let rate = b[2] >> 2 & 15;
    let ways = (b[2] & 1) << 2 | b[3] >> 6;
    (long > head && usize::from(rate) < RATES.len()).then_some((
        head,
        long,
        [(b[2] >> 6) + 1, rate, ways],
    ))
}

fn mp4a([kind, rate, ways]: [u8; 3]) -> Vec<u8> {
    let conf = [kind << 3 | rate >> 1, (rate & 1) << 7 | ways << 3];
    let mut esds = vec![0, 0, 0, 0, 3, 25, 0, 0, 0, 4, 17, 0x40, 0x15];
    esds.extend([0; 11]);
    esds.extend([5, 2, conf[0], conf[1], 6, 1, 2]);
    let hz = RATES[usize::from(rate)];
    let many = match ways {
        0 => 2,
        7 => 8,
        n => i32::from(n),
    };
    // A number of 16 bits before the point has no place for more.
    let hz = if hz > 65_535 { 0 } else { (hz << 16) as i32 };
    let e = row(&[0, 1, 0, 0, many << 16 | 16, 0, hz]);
    bx(b"mp4a", &[&e, &bx(b"esds", &[&esds])])
}

#[derive(Default)]
struct Sound {
    made: Option<Making>,
    used: [u8; 3],
    /// A frame can go on in the next packet.
    rest: Vec<u8>,
}
impl Sound {
    /// `pts`: of the first frame that begins in `data`.
    fn take(&mut self, data: &[u8], pts: Option<i64>, side: &mut Side) -> Res<()> {
        let old = self.rest.len();
        let mut all = std::mem::take(&mut self.rest);
        all.extend(data);
        let (mut i, mut pts) = (0, pts);
        while i + 7 <= all.len() {
            let Some((head, long, what)) = adts(&all[i..]) else {
                i += 1;
                continue;
            };
            if i + long > all.len() {
                break;
            }
            if what != self.used {
                self.used = what;
                let made = self.made.get_or_insert_with(|| {
                    let media = table(b"smhd", 0, &[0], &[]);
                    let hz = i64::from(RATES[usize::from(what[1])]);
                    Making::new(crate::ts::head(b"soun", 0, 0, &media), hz)
                });
                made.described_as(mp4a(what), side)?;
            }
            let made = self.made.as_mut().expect("just made");
            let t = &mut made.track;
            if i >= old
                && let Some(p) = pts.take()
            {
                let said = p * t.scale / CLOCK;
                if t.begin.is_none() {
                    t.begin = Some(said);
                    t.end = said;
                }
                let off = said + t.add - t.end;
                // A little off is only rounding; a hole is kept, a jump is not.
                if off > JUMP * t.scale || off < -t.scale / 2 {
                    t.add -= off;
                } else if off > t.scale / 10 {
                    t.goes_on_at(t.end + off);
                }
            }
            if t.begin.is_none() {
                t.begin = Some(0);
            }
            let lasts = 1024 * t.scale / i64::from(RATES[usize::from(what[1])]);
            made.add(&all[i + head..i + long], lasts, 0, true, side)?;
            i += long;
        }
        // Noise between the frames must not pile up.
        self.rest = all[i.min(all.len())..].to_vec();
        Ok(())
    }
}

// --- The packets ---

/// What one program number carries, collected until the next begins.
struct Way {
    pid: u16,
    sound: bool,
    data: Vec<u8>,
    begun: bool,
    /// The clock has 33 bits and begins again after 26 hours.
    last: i64,
}

fn stamp(b: &[u8]) -> Option<i64> {
    let b = b.get(..5)?;
    let n = |i: usize| i64::from(b[i]);
    Some((n(0) >> 1 & 7) << 30 | n(1) << 22 | (n(2) >> 1) << 15 | n(3) << 7 | n(4) >> 1)
}

impl Way {
    fn done(&mut self, picture: &mut Picture, sound: &mut Sound, side: &mut Side) -> Res<()> {
        let d = std::mem::take(&mut self.data);
        if d.len() < 9 || d[..3] != [0, 0, 1] {
            return Ok(());
        }
        let from = 9 + usize::from(d[8]);
        let Some(data) = d.get(from..) else {
            return Ok(());
        };
        let mut pts = (d[7] & 0x80 != 0).then(|| stamp(&d[9..])).flatten();
        let mut dts = (d[7] & 0x40 != 0)
            .then(|| stamp(&d[14.min(d.len())..]))
            .flatten()
            .or(pts);
        for t in [&mut dts, &mut pts].into_iter().flatten() {
            while *t + (1 << 32) < self.last {
                *t += 1 << 33;
            }
        }
        if let Some(t) = dts {
            self.last = t;
        }
        if self.sound {
            return sound.take(data, pts, side);
        }
        // A picture without a time of its own belongs right behind the one before it.
        let (Some(p), Some(t)) = (pts, dts) else {
            let t = self.last + 1;
            self.last = t;
            return picture.take(data, t, t, side);
        };
        picture.take(data, p, t, side)
    }
}

fn add(tracks: &mut Tracks, kind: [u8; 4], made: Option<Making>, side: &mut Side) -> Res<()> {
    if let Some(mut m) = made {
        m.flush(side)?;
        if m.track.keys.is_empty() {
            m.track.keys.push(1);
        }
        tracks.push((kind, m.track));
    }
    Ok(())
}

/// Adds the tracks of a transport stream, or of sound that comes without one. A kind that an earlier file
/// had already is left out.
pub(crate) fn streams(f: &mut File, side: &mut Side, tracks: &mut Tracks, go: Go) -> Res<()> {
    f.seek(SeekFrom::Start(0)).map_err(say)?;
    let mut f = BufReader::with_capacity(1 << 20, f);
    let had = |kind: &[u8; 4]| tracks.iter().any(|t| &t.0 == kind);
    let (no_picture, no_sound) = (had(b"vide"), had(b"soun"));
    let (mut picture, mut sound) = (Picture::default(), Sound::default());
    let mut ways: Vec<Way> = Vec::new();
    let (mut table_pid, mut other, mut seen) = (None, false, 0u64);
    let mut b = [0u8; PACKET];
    if !whole_packet(&mut f, &mut b)? {
        return Err(NO.into());
    }
    if b[0] != 0x47 {
        f.seek(SeekFrom::Start(0)).map_err(say)?;
        packed(&mut f, &mut sound, side, go)?;
        return add(tracks, *b"soun", sound.made, side);
    }
    loop {
        seen += 1;
        if seen.is_multiple_of(4096) && !go() {
            return Err(STOPPED.into());
        }
        if b[0] != 0x47 {
            // Out of step: to the next packet.
            let step = b.iter().position(|x| *x == 0x47).unwrap_or(PACKET);
            b.copy_within(step.., 0);
            if f.read_exact(&mut b[PACKET - step..]).is_err() {
                break;
            }
            continue;
        }
        let pid = u16::from(b[1] & 31) << 8 | u16::from(b[2]);
        let begins = b[1] & 0x40 != 0;
        let from = match b[3] >> 4 & 3 {
            1 => 4,
            3 => 5 + usize::from(b[4]),
            _ => PACKET,
        };
        if let Some(data) = b.get(from..).filter(|d| !d.is_empty()) {
            if (pid == 0 || Some(pid) == table_pid) && begins {
                // Tables of more than one packet don't occur for two or three tracks.
                let t = data.get(1 + usize::from(data[0])..).unwrap_or(&[]);
                let n = |i: usize| t.get(i).map_or(0, |x| usize::from(*x));
                let end = (3 + ((n(1) & 15) << 8 | n(2)))
                    .saturating_sub(4)
                    .min(t.len());
                if pid == 0 {
                    table_pid = (8..end)
                        .step_by(4)
                        .find(|i| n(*i) << 8 | n(i + 1) != 0)
                        .map(|i| ((n(i + 2) & 31) << 8 | n(i + 3)) as u16);
                } else if t.first() == Some(&2) {
                    let mut i = 12 + ((n(10) & 15) << 8 | n(11));
                    // Of several languages the first. After an insertion it can have another number.
                    let mut taken = [no_picture, no_sound];
                    while i + 5 <= end {
                        let own = ((n(i + 1) & 31) << 8 | n(i + 2)) as u16;
                        let kind = n(i);
                        i += 5 + ((n(i + 3) & 15) << 8 | n(i + 4));
                        if kind == 0xDB || kind == 0xCF {
                            return Err(PROTECTED.into());
                        }
                        if kind == 0x1B || kind == 0x0F {
                            let sound = kind == 0x0F;
                            let is_new = !std::mem::replace(&mut taken[usize::from(sound)], true);
                            if is_new && !ways.iter().any(|w| w.pid == own) {
                                ways.push(Way {
                                    pid: own,
                                    sound,
                                    data: Vec::new(),
                                    begun: false,
                                    last: 0,
                                });
                            }
                        } else {
                            // H.265, MPEG-2, AC-3, MP3.
                            other |= [1, 2, 3, 4, 0x10, 0x11, 0x24, 0x81, 0x87].contains(&kind)
                                && !(no_picture && [1, 2, 0x10, 0x24].contains(&kind));
                        }
                    }
                }
            } else if let Some(w) = ways.iter_mut().find(|w| w.pid == pid) {
                if begins {
                    w.done(&mut picture, &mut sound, side)?;
                    w.begun = true;
                }
                if w.begun {
                    w.data.extend(data);
                }
                if w.data.len() > 64_000_000 {
                    return broken();
                }
            }
        }
        if !whole_packet(&mut f, &mut b)? {
            break;
        }
    }
    if other {
        return Err(OTHER.into());
    }
    for w in &mut ways {
        w.done(&mut picture, &mut sound, side)?;
    }
    add(tracks, *b"vide", picture.made, side)?;
    add(tracks, *b"soun", sound.made, side)
}

fn whole_packet(f: &mut impl Read, b: &mut [u8; PACKET]) -> Res<bool> {
    match f.read_exact(b) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => Ok(false),
        Err(e) => Err(say(e)),
    }
}

/// Sound without packets around it; each piece says its time in a tag before it.
fn packed(f: &mut (impl Read + Seek), sound: &mut Sound, side: &mut Side, go: Go) -> Res<()> {
    let (mut b, mut time) = ([0u8; 10], None);
    let mut count = 0u64;
    while f.read_exact(&mut b).is_ok() {
        count += 1;
        if count.is_multiple_of(4096) && !go() {
            return Err(STOPPED.into());
        }
        if &b[..3] == b"ID3" {
            let long = b[6..10]
                .iter()
                .fold(0usize, |a, x| a << 7 | usize::from(x & 127));
            let mut tag = vec![0; long.min(1 << 20)];
            f.read_exact(&mut tag).map_err(say)?;
            let owner = b"com.apple.streaming.transportStreamTimestamp\0";
            if let Some(i) = tag.windows(owner.len()).position(|w| w == owner)
                && let Some(t) = tag.get(i + owner.len()..i + owner.len() + 8)
            {
                let t = i64::from_be_bytes(t.try_into().expect("eight"));
                time = Some(t & ((1 << 33) - 1));
            }
            continue;
        }
        let Some((_, long, _)) = adts(&b) else {
            return Err(OTHER.into());
        };
        let mut frame = b.to_vec();
        frame.resize(long.max(10), 0);
        if f.read_exact(&mut frame[10..]).is_err() {
            break;
        }
        sound.take(&frame, time.take(), side)?;
    }
    Ok(())
}

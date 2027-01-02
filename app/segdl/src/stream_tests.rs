use super::*;
use std::process::Command;

const BASE: &str = "https://v.example/a/master.m3u8?t=1";

#[test]
fn a_file_is_called_as_the_server_says() {
    for (said, url, name) in [
        ("", "https://a.example/b/My%20film.pdf?x=1#y", "My film.pdf"),
        (
            "attachment; filename=\"a b.zip\"",
            "https://a.example/get",
            "a b.zip",
        ),
        (
            "attachment; filename=\"x\"; filename*=UTF-8''gr%C3%BC%C3%9Fe.txt",
            "https://a.example/get",
            "grüße.txt",
        ),
        (
            "attachment; FILENAME=../../etc/x",
            "https://a.example/",
            ".._.._etc_x",
        ),
        ("inline", "https://a.example/", "download"),
        ("", "https://a.example/100%", "100%"),
    ] {
        assert_eq!(called(said, url), name, "{said} {url}");
    }
}

#[test]
fn the_sizes_of_a_video() {
    let l = choices(
        r#"#EXTM3U
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="s",NAME="de",DEFAULT=NO,URI="de.m3u8"
#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="s",NAME="en",DEFAULT=YES,URI="en.m3u8"
#EXT-X-STREAM-INF:BANDWIDTH=800000,RESOLUTION=640x360,CODECS="avc1.4d,mp4a.40"
low/list.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=5000000,RESOLUTION=1920x1080,AUDIO="s"
/top/list.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=900000,RESOLUTION=640x360
https://b.example/better.m3u8
#EXT-X-STREAM-INF:BANDWIDTH=2000000,RESOLUTION=720x1280
stands.m3u8
"#,
        BASE,
    )
    .unwrap();
    let names: Vec<_> = l.iter().map(|q| &q.name[..]).collect();
    assert_eq!(names, ["1080p", "720p", "360p"]);
    assert_eq!(l[0].url, "https://v.example/top/list.m3u8");
    assert_eq!(l[0].sound, "https://v.example/a/en.m3u8");
    assert_eq!(l[2].url, "https://b.example/better.m3u8");
    assert_eq!(l[2].sound, "");
    let pieces = "#EXTM3U\n#EXTINF:4,\na.ts\n#EXT-X-ENDLIST";
    assert!(choices(pieces, BASE).unwrap().is_empty());
}

#[test]
fn the_pieces_of_a_video() {
    let r = reel(
        r#"#EXTM3U
#EXT-X-MEDIA-SEQUENCE:7
#EXT-X-MAP:URI="init.mp4",BYTERANGE="600@10"
#EXTINF:4.5,
#EXT-X-BYTERANGE:100@200
all.mp4
#EXTINF:4,
#EXT-X-BYTERANGE:50
all.mp4
#EXT-X-KEY:METHOD=AES-128,URI="k.bin",IV=0x0102
#EXTINF:3,title, with a comma
b.ts
#EXT-X-KEY:METHOD=NONE
#EXTINF:3,
c.ts
#EXT-X-ENDLIST"#,
        BASE,
    )
    .unwrap();
    let head = r[0].head.as_ref().unwrap();
    assert_eq!((head.from, head.size), (10, Some(600)));
    let places: Vec<_> = r.iter().map(|p| (p.from, p.size)).collect();
    assert_eq!(
        places,
        [(200, Some(100)), (300, Some(50)), (0, None), (0, None)]
    );
    assert!(r.iter().map(|p| p.number).eq(7..11));
    let key = r[2].key.as_ref().unwrap();
    assert_eq!(key.url, "https://v.example/a/k.bin");
    assert_eq!(key.iv.unwrap()[13..], [0, 1, 2]);
    assert!(r[3].key.is_none());
    assert!((r.iter().map(|p| p.seconds).sum::<f64>() - 14.5).abs() < 0.001);
}

#[test]
fn what_is_refused() {
    let no = |t: &str| reel(t, BASE).unwrap_err();
    let key = |k: &str| {
        no(&format!(
            "#EXTM3U\n#EXT-X-KEY:{k}\n#EXTINF:4,\na.ts\n#EXT-X-ENDLIST"
        ))
    };
    assert_eq!(no("#EXTM3U\n#EXTINF:4,\na.ts"), LIVE);
    assert_eq!(key("METHOD=SAMPLE-AES,URI=\"skd://x\""), PROTECTED);
    assert_eq!(
        key("METHOD=AES-128,KEYFORMAT=\"com.apple.streamingkeydelivery\",URI=\"k\""),
        PROTECTED
    );
    no("<html>");
    // A page on the web gets nothing of this computer and its network.
    for to in [
        "file:///etc/passwd",
        "http://127.0.0.1/a.ts",
        "http://localhost:8080/a.ts",
        "http://192.168.1.1/a.ts",
        "http://[::1]/a.ts",
        "http://[::ffff:10.0.0.1]/a.ts",
        "http://printer.local/a.ts",
    ] {
        no(&format!("#EXTM3U\n#EXTINF:4,\n{to}\n#EXT-X-ENDLIST"));
    }
    assert!(at("http://127.0.0.1:8000/x/a.m3u8", "b.ts").is_ok());
}

#[test]
fn a_locked_piece_is_opened() {
    use aes::cipher::{BlockEncryptMut, KeyIvInit, block_padding::Pkcs7};
    let key: [u8; 16] = std::array::from_fn(|i| i as u8);
    let shut = cbc::Encryptor::<aes::Aes128>::new(&key.into(), &u128::to_be_bytes(9).into())
        .encrypt_padded_vec_mut::<Pkcs7>(b"stars");
    let locked = "#EXTM3U\n#EXT-X-MEDIA-SEQUENCE:9\n#EXT-X-KEY:METHOD=AES-128,URI=\"k\"\n#EXTINF:1,\na.ts\n#EXT-X-ENDLIST";
    let p = &reel(locked, BASE).unwrap()[0];
    assert_eq!(open(&shut, key, p).unwrap(), b"stars");
    assert!(open(&shut[..7], key, p).is_err());
}

#[test]
fn a_picture_before_a_piece_is_left_out() {
    let stream: Vec<u8> = (0..188 * 7)
        .map(|i| if i % 188 == 0 { 0x47 } else { 1 })
        .collect();
    assert_eq!(begins(&stream), 0);
    let mut hidden = vec![0; 70];
    hidden[..2].copy_from_slice(&[0x89, 0x47]);
    hidden.extend(&stream);
    assert_eq!(begins(&hidden), 70);
    assert_eq!(begins(&[0; 40]), 0);
}

/// Of several streams on a page, the one that is as long as the film.
#[test]
fn the_stream_that_fits() {
    let all = || {
        vec![
            ("ad", 15.0),
            ("film", 1204.5),
            ("clip", 95.0),
            ("unknown", 0.0),
        ]
    };
    assert_eq!(fitting(all(), 1200.0), Some("film"));
    assert_eq!(fitting(all(), 14.0), Some("ad"));
    assert_eq!(fitting(all(), 0.0), Some("ad"));
    assert_eq!(fitting(all(), 5000.0), Some("ad"));
    assert_eq!(fitting(Vec::<((), f64)>::new(), 10.0), None);
}

// --- Whole films, made with ffmpeg where it is installed ---

fn ffmpeg(args: &[&str]) -> bool {
    Command::new("ffmpeg")
        .args(["-v", "error", "-y"])
        .args(args)
        .status()
        .is_ok_and(|s| s.success())
}
/// What ffprobe says of each stream; the decoder must find nothing to complain of.
fn probe(film: &Path, what: &str) -> Vec<String> {
    let run = |name: &str, args: &[&str]| {
        let out = Command::new(name).args(args).output().unwrap();
        (
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let film = film.to_str().unwrap();
    let (_, bad) = run("ffmpeg", &["-v", "error", "-i", film, "-f", "null", "-"]);
    assert_eq!(bad, "", "{film}");
    let of = format!("stream={what}");
    let (said, _) = run(
        "ffprobe",
        &["-v", "error", "-show_entries", &of, "-of", "csv=p=0", film],
    );
    said.lines().map(str::to_string).collect()
}

const SOURCE: [&str; 8] = [
    "-f",
    "lavfi",
    "-i",
    "testsrc2=size=322x182:rate=25:duration=12",
    "-f",
    "lavfi",
    "-i",
    "sine=frequency=440:sample_rate=44100:duration=12",
];

fn folder(name: &str) -> Option<PathBuf> {
    let dir = std::env::temp_dir().join(format!("film-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Not on every computer, and then not with every kind of picture.
    let there = ffmpeg(&[
        "-f",
        "lavfi",
        "-i",
        "testsrc2=duration=1",
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        dir.join("try.ts").to_str().unwrap(),
    ]);
    if !there {
        eprintln!("left out: no ffmpeg with libx264 here");
    }
    there.then_some(dir)
}

fn put_together(dir: &Path, from: &[&str]) -> (Res<bool>, PathBuf) {
    let from: Vec<PathBuf> = from.iter().map(|f| dir.join(f)).collect();
    let to = dir.join("film.mp4");
    (join(&from, &dir.join("side"), &to, &|| true), to)
}

#[test]
fn a_film_in_a_transport_stream() {
    let Some(dir) = folder("ts") else { return };
    let ts = dir.join("a.ts");
    let mut args = SOURCE.to_vec();
    // Pictures out of their order, and an odd size: what has to be read out of the description.
    args.extend([
        "-c:v", "libx264", "-bf", "2", "-pix_fmt", "yuv420p", "-c:a", "aac", "-ac", "2",
    ]);
    args.push(ts.to_str().unwrap());
    assert!(ffmpeg(&args));
    let (made, film) = put_together(&dir, &["a.ts"]);
    assert_eq!(made, Ok(false));
    let what = "codec_name,width,height,nb_frames,sample_rate";
    let said = probe(&film, what);
    assert_eq!(said[0], "h264,322,182,300");
    assert!(said[1].starts_with("aac,44100,5"), "{said:?}");
    let long = probe(&film, "duration");
    assert!(
        long.iter()
            .all(|d| (d.parse::<f64>().unwrap() - 12.0).abs() < 0.1),
        "{long:?}"
    );

    // The same twice: an insertion whose clock begins again.
    let one = std::fs::read(&ts).unwrap();
    std::fs::write(dir.join("b.ts"), [&one[..], &one[..]].concat()).unwrap();
    let (made, film) = put_together(&dir, &["b.ts"]);
    assert_eq!(made, Ok(false));
    let long = probe(&film, "duration");
    assert!(
        long.iter()
            .all(|d| (d.parse::<f64>().unwrap() - 24.0).abs() < 0.3),
        "{long:?}"
    );

    // Cut off anywhere, or with rubbish in it, it must not bring us down.
    for cut in [1, 187, 189, 1000, one.len() / 2 + 77] {
        std::fs::write(dir.join("c.ts"), &one[..cut]).unwrap();
        let _ = put_together(&dir, &["c.ts"]);
    }
    let mut bad = one.clone();
    for i in (0..bad.len()).step_by(997) {
        bad[i] = bad[i].wrapping_mul(31).wrapping_add(7);
    }
    std::fs::write(dir.join("d.ts"), bad).unwrap();
    let _ = put_together(&dir, &["d.ts"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_film_in_parts_of_an_mp4_with_its_own_sound() {
    let Some(dir) = folder("mp4") else { return };
    let flags = [
        "-movflags",
        "frag_keyframe+empty_moov+default_base_moof",
        "-f",
        "mp4",
    ];
    for (name, how) in [
        (
            "v.mp4",
            &["-an", "-c:v", "libx264", "-pix_fmt", "yuv420p"][..],
        ),
        ("s.mp4", &["-vn", "-c:a", "aac"][..]),
    ] {
        let to = dir.join(name);
        let all = [&SOURCE[..], how, &flags[..], &[to.to_str().unwrap()][..]].concat();
        assert!(ffmpeg(&all));
    }
    let (made, film) = put_together(&dir, &["v.mp4", "s.mp4"]);
    assert_eq!(made, Ok(false));
    let said = probe(&film, "codec_name,width,height,nb_frames");
    assert_eq!(said[0], "h264,322,182,300");
    assert!(said[1].starts_with("aac,5"), "{said:?}");
    let one = std::fs::read(dir.join("v.mp4")).unwrap();
    for cut in [9, 40, 700, one.len() / 2 + 3] {
        std::fs::write(dir.join("c.mp4"), &one[..cut]).unwrap();
        let _ = put_together(&dir, &["c.mp4"]);
    }
    let mut bad = one.clone();
    for i in (8..bad.len()).step_by(61) {
        bad[i] = bad[i].wrapping_mul(31).wrapping_add(7);
    }
    std::fs::write(dir.join("d.mp4"), bad).unwrap();
    let _ = put_together(&dir, &["d.mp4"]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn sound_without_packets_and_kinds_we_do_not_take_apart() {
    let Some(dir) = folder("other") else { return };
    let (v, s, h) = (dir.join("v.ts"), dir.join("s.aac"), dir.join("h.ts"));
    let to = |p: &PathBuf| p.to_str().unwrap().to_string();
    let plain = ["-an", "-c:v", "libx264", "-pix_fmt", "yuv420p"];
    assert!(ffmpeg(&[&SOURCE[..], &plain, &[&to(&v)[..]]].concat()));
    assert!(ffmpeg(
        &[&SOURCE[..], &["-vn", "-c:a", "aac", &to(&s)[..]]].concat()
    ));
    let (made, film) = put_together(&dir, &["v.ts", "s.aac"]);
    assert_eq!(made, Ok(false));
    assert_eq!(probe(&film, "codec_name"), ["h264", "aac"]);
    // MPEG-2: kept as it came.
    assert!(ffmpeg(
        &[
            &SOURCE[..],
            &["-c:v", "mpeg2video", "-c:a", "mp2", &to(&h)[..]]
        ]
        .concat()
    ));
    assert_eq!(put_together(&dir, &["h.ts"]).0, Ok(true));
    let _ = std::fs::remove_dir_all(dir);
}

/// A small server: each address once, then 410. Says what it was asked.
fn once(
    answers: &'static [(&'static str, &'static str, &'static [u8])],
) -> (u16, Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::{BufRead, BufReader};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let (port, seen) = (
        l.local_addr().unwrap().port(),
        Arc::new(std::sync::Mutex::new(Vec::new())),
    );
    let to = seen.clone();
    std::thread::spawn(move || {
        for c in l.incoming().flatten() {
            let mut head = String::new();
            let mut from = BufReader::new(&c);
            while from.read_line(&mut head).is_ok_and(|n| n > 2) {}
            let path = head.split(' ').nth(1).unwrap_or_default().to_string();
            let before = to
                .lock()
                .unwrap()
                .iter()
                .any(|h: &String| h.split(' ').nth(1) == Some(&path));
            to.lock().unwrap().push(head);
            let (status, more, body) = match answers.iter().find(|a| a.0 == path) {
                Some(a) if !before => (
                    if a.1.starts_with("Location") {
                        302
                    } else {
                        200
                    },
                    a.1,
                    a.2,
                ),
                _ => (410, "X: y", &b"gone"[..]),
            };
            let more = more.replace("PORT", &port.to_string());
            let _ = write!(
                &c,
                "HTTP/1.1 {status} x\r\n{more}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = (&c).write_all(body);
        }
    });
    (port, seen)
}

fn from_page(page: String) -> Visitor {
    Visitor {
        page,
        user_agent: "test".into(),
        cookies: Arc::new(|_, tell| {
            let _ = tell.send(None);
        }),
        referer: |_, _| None,
        origin: true,
    }
}

#[test]
fn a_link_that_works_once_gives_name_and_file() {
    let (port, seen) = once(&[(
        "/f",
        "Content-Disposition: attachment; filename=\"a b.zip\"",
        b"all of it",
    )]);
    let url = format!("http://127.0.0.1:{port}/f");
    let (tell, said) = std::sync::mpsc::channel();
    let page = || from_page("http://localhost/page".into());
    name_of(page(), url.clone(), move |n| tell.send(n).unwrap());
    let wait = Duration::from_secs(10);
    assert_eq!(said.recv_timeout(wait).unwrap().as_deref(), Some("a b.zip"));
    let to = std::env::temp_dir().join(format!("once-{}", std::process::id()));
    let (tell, done) = std::sync::mpsc::channel();
    let emit: Emit = Arc::new(move |r| {
        if !matches!(r, Report::Progress { .. }) {
            let _ = tell.send(matches!(r, Report::Done));
        }
    });
    let film = Film {
        url: url.clone(),
        ..Default::default()
    };
    spawn_file(emit, page(), film, to.clone(), true);
    assert!(done.recv_timeout(wait).unwrap());
    assert_eq!(std::fs::read(&to).unwrap(), b"all of it");
    let _ = std::fs::remove_file(&to);
    assert_eq!(seen.lock().unwrap().len(), 1, "one request for both");
    assert!(!seen.lock().unwrap()[0].to_lowercase().contains("origin:"));
    // Used up: no name, so that the engine can try.
    let (tell, said) = std::sync::mpsc::channel();
    name_of(page(), url, move |n| tell.send(n).unwrap());
    assert_eq!(said.recv_timeout(wait).unwrap(), None);
}

#[test]
fn a_page_on_the_web_gets_nothing_from_home() {
    for home in [
        "http://127.0.0.1/",
        "http://0.1.2.3/",
        "http://100.100.1.1/",
        "http://192.168.1.1/",
        "http://[::ffff:10.0.0.1]/",
        "http://[fe80::1]/",
        "http://nas.lan/",
        "http://x.internal./",
        "http://2130706433/",
    ] {
        assert!(at_home(&Url::parse(home).unwrap()), "{home}");
    }
    for web in [
        "https://example.org/",
        "http://100.128.0.1/",
        "http://8.8.8.8/",
    ] {
        assert!(!at_home(&Url::parse(web).unwrap()), "{web}");
    }
    let (port, seen) = once(&[
        ("/r", "Location: http://127.0.0.1:PORT/secret", b""),
        ("/h", "Location: http://127.0.0.1:PORT/open", b""),
        ("/secret", "X: y", b"secret"),
        ("/open", "X: y", b"open"),
    ]);
    let asked = |c: reqwest::Client, url: String| {
        runtime()
            .block_on(async move { Ok::<_, reqwest::Error>(c.get(url).send().await?.status()) })
    };
    let named = crate::fetch::builder()
        .resolve("site.example", ([127, 0, 0, 1], port).into())
        .build()
        .unwrap();
    assert!(asked(named, format!("http://site.example:{port}/r")).is_err());
    assert!(asked(client().clone(), format!("http://127.0.0.1:{port}/h")).is_ok());
    // A name that leads home, asked for by a page on the web.
    let outside = runtime().block_on(client_of("http://8.8.8.8/")).clone();
    assert!(asked(outside, format!("http://localhost:{port}/secret")).is_err());
    let seen = seen.lock().unwrap();
    assert!(!seen.iter().any(|h| h.contains("/secret")), "{seen:?}");
}

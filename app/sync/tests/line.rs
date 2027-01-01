//! Whole connections over this computer's own network, with a phone played by the test.

#![allow(deprecated)] // as in src/serve.rs
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, StreamOwned};
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::{TcpStream, UdpSocket};
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use sync::{Device, Handler, Identity, Sync, fingerprint, read_frame, write_frame};

struct Browser(Mutex<Sender<(u64, String)>>);
impl Handler for Browser {
    fn asked(&self, number: u64, name: &str, _: &str) {
        let _ = self.0.lock().unwrap().send((number, name.into()));
    }
    fn changed(&self) {}
    fn answer(&self, d: &Device, m: &Value) -> Value {
        assert!(m["do"] != "stumble", "on purpose");
        json!({ "ok": true, "to": d.name, "echo": m["text"] })
    }
}

struct Place {
    sync: Sync,
    asked: Receiver<(u64, String)>,
    me: Identity,
    dir: PathBuf,
}
fn place(name: &str) -> Place {
    let dir = std::env::temp_dir().join(format!("cnst-sync-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let me = Identity::new().unwrap();
    let (sync, asked) = open(&me, &dir);
    Place {
        sync,
        asked,
        me,
        dir,
    }
}
fn open(me: &Identity, dir: &std::path::Path) -> (Sync, Receiver<(u64, String)>) {
    let (tx, rx) = channel();
    (
        Sync::new(
            me.clone(),
            &dir.join("devices.json"),
            "Desk",
            0,
            Box::new(Browser(Mutex::new(tx))),
        ),
        rx,
    )
}
impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

#[derive(Debug)]
struct Only(String);
impl ServerCertVerifier for Only {
    fn verify_server_cert(
        &self,
        c: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        if fingerprint(c) == self.0 {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General("another computer".into()))
        }
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("no".into()))
    }
    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        rustls::crypto::verify_tls13_signature(
            m,
            c,
            d,
            &rustls::crypto::ring::default_provider().signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        rustls::crypto::ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

type Line = StreamOwned<ClientConnection, TcpStream>;
struct Phone(Identity);
impl Phone {
    fn new() -> Self {
        Self(Identity::new().unwrap())
    }
    /// Connects and says hello. An error is a door that stayed shut.
    fn call(&self, port: u16, computer: &str, hello: Value) -> std::io::Result<(Line, Value)> {
        let text = self.0.to_text();
        let key = B64.decode(text.split_once('.').unwrap().1).unwrap();
        let mut c =
            ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_protocol_versions(&[&rustls::version::TLS13])
                .unwrap()
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(Only(computer.into())))
                .with_client_auth_cert(
                    vec![CertificateDer::from(self.0.certificate.clone())],
                    PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key)),
                )
                .unwrap();
        c.alpn_protocols = vec![sync::PROTOCOL.to_vec()];
        let tcp = TcpStream::connect(("127.0.0.1", port))?;
        tcp.set_read_timeout(Some(Duration::from_secs(10)))?;
        let tls = ClientConnection::new(Arc::new(c), ServerName::try_from("device").unwrap())
            .map_err(std::io::Error::other)?;
        let mut line = StreamOwned::new(tls, tcp);
        write_frame(&mut line, &hello)?;
        let a = read_frame(&mut line, 100_000)?;
        Ok((line, a))
    }
}
/// (fingerprint, secret, port) out of a code.
fn read(code: &str) -> (String, String, u16) {
    let p: Vec<&str> = code.split('|').collect();
    assert_eq!((p[0], p.len()), ("CNST1", 5));
    (p[1].into(), p[2].into(), p[3].parse().unwrap())
}
fn pair(p: &Place, phone: &Phone) -> (u16, String) {
    let (fp, secret, port) = read(&p.sync.offer().unwrap());
    let (mut line, a) = phone
        .call(
            port,
            &fp,
            json!({"hello": 1, "name": "Pocket", "kind": "phone", "secret": secret}),
        )
        .unwrap();
    assert_eq!(a, json!({"wait": true}));
    let (n, name) = p.asked.recv_timeout(Duration::from_secs(5)).unwrap();
    assert_eq!(name, "Pocket");
    p.sync.decide(n, true);
    let a = read_frame(&mut line, 100_000).unwrap();
    assert_eq!((&a["ok"], &a["name"]), (&json!(true), &json!("Desk")));
    (port, a["find"].as_str().unwrap().into())
}

#[test]
fn pairs_talks_and_comes_back_after_a_restart() {
    let mut p = place("pair");
    assert_eq!(p.sync.port(), None, "nobody to listen to yet");
    let phone = Phone::new();
    let (port, _) = pair(&p, &phone);
    let fp = p.me.fingerprint();
    let (mut line, a) = phone.call(port, &fp, json!({"hello": 1})).unwrap();
    assert_eq!(a["ok"], json!(true));
    let long = "x".repeat(300_000);
    write_frame(&mut line, &json!({"do": "echo", "text": long})).unwrap();
    let a = read_frame(&mut line, 1_000_000).unwrap();
    assert_eq!(
        (&a["to"], a["echo"].as_str().unwrap().len()),
        (&json!("Pocket"), 300_000)
    );
    drop(line);
    let (again, asked) = open(&p.me, &p.dir);
    (p.sync, p.asked) = (again, asked);
    let port = p.sync.port().expect("listens again by itself");
    assert_eq!(
        phone.call(port, &fp, json!({"hello": 1})).unwrap().1["ok"],
        json!(true)
    );
}

#[test]
fn a_stranger_and_a_removed_device_are_shut_out() {
    let p = place("shut");
    let (a, b) = (Phone::new(), Phone::new());
    let (port, _) = pair(&p, &a);
    pair(&p, &b);
    let fp = p.me.fingerprint();
    assert!(
        Phone::new().call(port, &fp, json!({"hello": 1})).is_err(),
        "a stranger"
    );
    let (mut line, _) = a.call(port, &fp, json!({"hello": 1})).unwrap();
    p.sync.remove(&a.0.fingerprint()).unwrap();
    write_frame(&mut line, &json!({"do": "echo"})).unwrap();
    assert_eq!(
        read_frame(&mut line, 1000).unwrap(),
        json!({"no": "unknown"}),
        "in an open connection too"
    );
    assert!(
        a.call(port, &fp, json!({"hello": 1})).is_err(),
        "and at the door"
    );
    // The other one leaves by itself; then there is nobody left to listen to.
    let (mut line, _) = b.call(port, &fp, json!({"hello": 1})).unwrap();
    write_frame(&mut line, &json!({"do": "leave"})).unwrap();
    assert_eq!(read_frame(&mut line, 1000).unwrap()["ok"], json!(true));
    assert!(p.sync.devices().is_empty());
}

#[test]
fn a_code_works_once_and_only_with_its_secret() {
    let p = place("code");
    let (fp, secret, port) = read(&p.sync.offer().unwrap());
    let hello = |s: &str| json!({"hello": 1, "name": "x", "secret": s});
    for bad in ["", "AAAA", &B64.encode([0u8; 16]), "%%%"] {
        assert_eq!(
            Phone::new().call(port, &fp, hello(bad)).unwrap().1,
            json!({"no": "code"})
        );
    }
    assert_eq!(
        Phone::new().call(port, &fp, json!([])).unwrap().1,
        json!({"no": "code"}),
        "the fifth wrong one"
    );
    assert!(
        Phone::new().call(port, &fp, hello(&secret)).is_err(),
        "now the right one is void too"
    );

    let (fp, secret, port) = read(&p.sync.offer().unwrap());
    let (mut line, _) = Phone::new().call(port, &fp, hello(&secret)).unwrap();
    assert!(
        Phone::new().call(port, &fp, hello(&secret)).is_err(),
        "it was used"
    );
    let (n, _) = p.asked.recv_timeout(Duration::from_secs(5)).unwrap();
    p.sync.decide(n, false);
    assert_eq!(
        read_frame(&mut line, 1000).unwrap(),
        json!({"no": "refused"})
    );
    assert!(p.sync.devices().is_empty());

    let (fp, secret, port) = read(&p.sync.offer().unwrap());
    p.sync.withdraw();
    assert!(
        Phone::new().call(port, &fp, hello(&secret)).is_err(),
        "taken off the screen"
    );
}

#[test]
fn the_phone_notices_another_computer() {
    let p = place("other");
    let (_, secret, port) = read(&p.sync.offer().unwrap());
    let other = Identity::new().unwrap().fingerprint();
    assert!(
        Phone::new()
            .call(port, &other, json!({"hello": 1, "secret": secret}))
            .is_err()
    );
}

#[test]
fn nobody_can_keep_the_others_out() {
    let p = place("crowd");
    let phone = Phone::new();
    let (port, _) = pair(&p, &phone);
    let fp = p.me.fingerprint();
    let hello = || phone.call(port, &fp, json!({"hello": 1}));
    // A mistake in the program ends one connection and takes no place from the others.
    for _ in 0..8 {
        let (mut line, _) = hello().unwrap();
        write_frame(&mut line, &json!({"do": "stumble"})).unwrap();
        assert!(read_frame(&mut line, 1000).is_err());
    }
    // From one address only a few at a time, and there is room again once they are gone.
    let idle: Vec<TcpStream> = (0..12)
        .map(|_| TcpStream::connect(("127.0.0.1", port)).unwrap())
        .collect();
    std::thread::sleep(Duration::from_millis(300));
    assert!(hello().is_err());
    let mut shut = 0;
    for t in &idle {
        t.set_read_timeout(Some(Duration::from_millis(50))).unwrap();
        let mut t = t;
        shut += match std::io::Read::read(&mut t, &mut [0u8; 9]) {
            Ok(n) => n == 0,
            Err(e) => e.kind() == std::io::ErrorKind::ConnectionReset,
        } as i32;
    }
    assert!(shut >= 6, "{shut}");
    drop(idle);
    std::thread::sleep(Duration::from_millis(300));
    assert!(hello().is_ok());
}

#[test]
fn noise_does_no_harm() {
    let p = place("noise");
    let phone = Phone::new();
    let (port, find) = pair(&p, &phone);
    for noise in [
        &b"GET / HTTP/1.1\r\n\r\n"[..],
        &[0u8; 3000],
        &[0x16, 3, 1, 255, 255],
        b"",
    ] {
        let mut t = TcpStream::connect(("127.0.0.1", port)).unwrap();
        t.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
        let _ = t.write_all(noise);
        let _ = t.shutdown(std::net::Shutdown::Write);
        let mut said = Vec::new();
        let _ = t.read_to_end(&mut said);
        assert!(said.len() < 20, "at most an alert: {said:?}");
    }
    // A known device that announces far too much, and one that sends no JSON.
    let fp = p.me.fingerprint();
    for bad in [&[255u8, 255, 255, 255][..], &[0, 0, 0, 3, b'{', b'{', b'{']] {
        let (mut line, _) = phone.call(port, &fp, json!({"hello": 1})).unwrap();
        line.write_all(bad).unwrap();
        line.flush().unwrap();
        assert!(read_frame(&mut line, 1000).is_err());
    }
    // It is still there, and is found by the one it knows.
    assert!(phone.call(port, &fp, json!({"hello": 1})).is_ok());
    let u = UdpSocket::bind("127.0.0.1:0").unwrap();
    u.set_read_timeout(Some(Duration::from_millis(700)))
        .unwrap();
    let time = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let mut b = [0u8; 100];
    u.send_to(&[1; 56], ("127.0.0.1", port)).unwrap();
    assert!(u.recv(&mut b).is_err(), "no answer to a stranger");
    let (q, want) = sync::ask(&find, time, [5; 16]).unwrap();
    u.send_to(&q, ("127.0.0.1", port)).unwrap();
    let n = u.recv(&mut b).unwrap();
    assert_eq!(b[..n], want);
}

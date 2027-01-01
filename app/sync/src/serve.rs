//! The listening side. A stranger is turned away in the handshake already: apart from a certificate that names nothing,
//! it learns nothing. Only while a code is on the screen may an unknown certificate go one step further, to the secret.

use crate::{
    Device, Devices, Identity, Offer, PROTOCOL, address, clean, code, find, fingerprint, now,
    random,
};
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD as B64;
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, UnixTime};
use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::io::{Error, ErrorKind, Read, Result as Io, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpListener, TcpStream, UdpSocket};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

/// One fixed number, so that a firewall rule can name it. For TCP and, to be found again, UDP.
pub const PORT: u16 = 47815;
/// The largest message.
pub const LARGEST: usize = 8 * 1024 * 1024;
/// What someone may send who is not known yet.
const FIRST: usize = 4096;
const AT_ONCE: usize = 32;
/// From one address, so that nobody in the network can keep the others out.
const FROM_ONE: usize = 6;
/// The owner has this long to say yes.
const TO_DECIDE: Duration = Duration::from_secs(60);

/// What the browser does about it. All of it is called from other threads.
pub trait Handler: Send + std::marker::Sync + 'static {
    /// A device had the right code. `Sync::decide` with this number lets it in or not.
    fn asked(&self, number: u64, name: &str, kind: &str);
    /// The list of devices, or the code, is not what it was.
    fn changed(&self);
    /// What a known device wants, apart from what is done here.
    fn answer(&self, device: &Device, message: &Value) -> Value;
}

struct Inner {
    identity: Identity,
    name: String,
    port: u16,
    devices: Mutex<Devices>,
    offer: Mutex<Option<Offer>>,
    waiting: Mutex<HashMap<u64, Sender<bool>>>,
    number: AtomicU64,
    open: Mutex<Vec<Ipv4Addr>>,
    running: Mutex<Option<Running>>,
    handler: Box<dyn Handler>,
}

struct Running {
    stop: Arc<AtomicBool>,
    port: u16,
}

#[derive(Clone)]
pub struct Sync(Arc<Inner>);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Sync {
    /// Listens from the start if there is a device to listen to. `port`: `PORT`, or 0 in tests for any free one.
    pub fn new(
        identity: Identity,
        file: &Path,
        name: &str,
        port: u16,
        handler: Box<dyn Handler>,
    ) -> Self {
        let s = Self(Arc::new(Inner {
            identity,
            name: clean(name),
            port,
            devices: Mutex::new(Devices::load(file)),
            offer: Mutex::new(None),
            waiting: Mutex::new(HashMap::new()),
            number: AtomicU64::new(1),
            open: Mutex::new(Vec::new()),
            running: Mutex::new(None),
            handler,
        }));
        if let Err(e) = s.fit() {
            eprintln!("Sync: {e}");
        }
        s
    }

    pub fn devices(&self) -> Vec<Device> {
        lock(&self.0.devices).list.clone()
    }

    /// The port it listens on, if it does.
    pub fn port(&self) -> Option<u16> {
        lock(&self.0.running).as_ref().map(|r| r.port)
    }

    /// A new code for the screen. The one before is void.
    pub fn offer(&self) -> Result<String, String> {
        let offer = Offer::new()?;
        let secret = offer.secret;
        *lock(&self.0.offer) = Some(offer);
        if let Err(e) = self.fit() {
            *lock(&self.0.offer) = None;
            return Err(e);
        }
        let port = self.port().unwrap_or(self.0.port);
        Ok(code(
            &self.0.identity.fingerprint(),
            &secret,
            port,
            &address::addresses(),
        ))
    }

    /// The code is no longer on the screen.
    pub fn withdraw(&self) {
        *lock(&self.0.offer) = None;
        let _ = self.fit();
    }

    /// The owner's answer to `Handler::asked`.
    pub fn decide(&self, number: u64, yes: bool) {
        if let Some(to) = lock(&self.0.waiting).remove(&number) {
            let _ = to.send(yes);
        }
    }

    /// From this moment on it is a stranger, also in a connection that is open.
    pub fn remove(&self, id: &str) -> Result<(), String> {
        self.0.remove(id)?;
        self.fit()
    }

    /// Listens exactly while there is a reason to.
    fn fit(&self) -> Result<(), String> {
        let wanted = !lock(&self.0.devices).list.is_empty()
            || lock(&self.0.offer).as_ref().is_some_and(Offer::open)
            || !lock(&self.0.waiting).is_empty();
        let mut running = lock(&self.0.running);
        if wanted && running.is_none() {
            *running = Some(start(&self.0)?);
        } else if !wanted && let Some(r) = running.take() {
            r.end();
        }
        Ok(())
    }
}

impl Drop for Inner {
    fn drop(&mut self) {
        if let Some(r) = lock(&self.running).take() {
            r.end();
        }
    }
}

impl Running {
    /// Both threads wait for something to come in, so something is sent.
    fn end(&self) {
        self.stop.store(true, Ordering::SeqCst);
        let here = SocketAddr::from((Ipv4Addr::LOCALHOST, self.port));
        let _ = TcpStream::connect_timeout(&here, Duration::from_millis(500));
        if let Ok(u) = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)) {
            let _ = u.send_to(&[], here);
        }
    }
}

fn start(inner: &Arc<Inner>) -> Result<Running, String> {
    let taken = |e: Error| match e.kind() {
        ErrorKind::AddrInUse => format!(
            "Another program uses port {}, which sync needs.",
            inner.port
        ),
        _ => format!("This computer can't listen for your devices: {e}"),
    };
    let tcp = TcpListener::bind((Ipv4Addr::UNSPECIFIED, inner.port)).map_err(taken)?;
    let port = tcp.local_addr().map_err(taken)?.port();
    let udp = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, port)).map_err(taken)?;
    let config = Arc::new(config(inner)?);
    let stop = Arc::new(AtomicBool::new(false));

    let (me, end) = (Arc::downgrade(inner), stop.clone());
    std::thread::Builder::new()
        .name("sync".into())
        .spawn(move || {
            for c in tcp.incoming() {
                let Some(inner) = me.upgrade().filter(|_| !end.load(Ordering::SeqCst)) else {
                    return;
                };
                let Ok(c) = c else {
                    std::thread::sleep(Duration::from_millis(200)); // too many open files, for one
                    continue;
                };
                knock(inner, config.clone(), c);
            }
        })
        .map_err(|e| e.to_string())?;

    let (me, end) = (Arc::downgrade(inner), stop.clone());
    std::thread::Builder::new()
        .name("sync-find".into())
        .spawn(move || {
            let mut heard = VecDeque::new();
            let mut b = [0u8; 256];
            loop {
                let got = udp.recv_from(&mut b);
                let Some(inner) = me.upgrade().filter(|_| !end.load(Ordering::SeqCst)) else {
                    return;
                };
                let Ok((n, SocketAddr::V4(from))) = got else {
                    std::thread::sleep(Duration::from_millis(50));
                    continue;
                };
                if address::near(from.ip())
                    && let Some(a) =
                        find::answer_to(&b[..n], &lock(&inner.devices).list, now(), &mut heard)
                {
                    let _ = udp.send_to(&a, from);
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(Running { stop, port })
}

fn config(inner: &Arc<Inner>) -> Result<ServerConfig, String> {
    let text = |e: rustls::Error| format!("The encrypted connection could not be set up: {e}");
    // rustls would rather have its other library, for keys that a quantum computer can't break; that one is
    // built with C and NASM on every system, and this line stays between two devices of one person.
    #[allow(deprecated)]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let mut c = ServerConfig::builder_with_provider(provider.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(text)?
        .with_client_cert_verifier(Arc::new(Known {
            inner: Arc::downgrade(inner),
            provider,
        }))
        .with_single_cert(
            vec![CertificateDer::from(inner.identity.certificate.clone())],
            PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(inner.identity.key.clone())),
        )
        .map_err(text)?;
    c.alpn_protocols = vec![PROTOCOL.to_vec()];
    // Every connection shows its certificate again: a removed device must not come back on an old ticket.
    c.session_storage = Arc::new(rustls::server::NoServerSessionStorage {});
    c.send_tls13_tickets = 0;
    Ok(c)
}

/// Lets in the certificates it knows, and none signed by anybody.
#[derive(Debug)]
struct Known {
    inner: Weak<Inner>,
    provider: Arc<rustls::crypto::CryptoProvider>,
}

impl std::fmt::Debug for Inner {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Sync")
    }
}

impl ClientCertVerifier for Known {
    fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] {
        &[]
    }
    fn verify_client_cert(
        &self,
        cert: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        let ok = self.inner.upgrade().is_some_and(|i| {
            i.known(&fingerprint(cert)).is_some()
                || lock(&i.offer).as_ref().is_some_and(Offer::open)
        });
        if ok {
            Ok(ClientCertVerified::assertion())
        } else {
            Err(rustls::CertificateError::ApplicationVerificationFailure.into())
        }
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("TLS 1.3 only".into()))
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        // That the other side really holds the key of the certificate it shows.
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

/// A connection with an end: whoever sends one byte a minute does not keep it open.
struct Timed {
    tcp: TcpStream,
    until: Instant,
}

impl Timed {
    fn left(&self) -> Io<Option<Duration>> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            Err(ErrorKind::TimedOut.into())
        } else {
            Ok(Some(left))
        }
    }
}
impl Read for Timed {
    fn read(&mut self, b: &mut [u8]) -> Io<usize> {
        self.tcp.set_read_timeout(self.left()?)?;
        self.tcp.read(b)
    }
}
impl Write for Timed {
    fn write(&mut self, b: &[u8]) -> Io<usize> {
        self.tcp.set_write_timeout(self.left()?)?;
        self.tcp.write(b)
    }
    fn flush(&mut self) -> Io<()> {
        self.tcp.flush()
    }
}

type Line = StreamOwned<ServerConnection, Timed>;

/// Four bytes of length, then JSON.
pub fn write_frame(to: &mut impl Write, v: &Value) -> Io<()> {
    let text = serde_json::to_vec(v)?;
    if text.len() > LARGEST {
        return Err(Error::new(ErrorKind::InvalidData, "too large"));
    }
    to.write_all(&(text.len() as u32).to_be_bytes())?;
    to.write_all(&text)?;
    to.flush()
}

pub fn read_frame(from: &mut impl Read, most: usize) -> Io<Value> {
    let mut n = [0u8; 4];
    from.read_exact(&mut n)?;
    let n = u32::from_be_bytes(n) as usize;
    if n > most {
        return Err(Error::new(ErrorKind::InvalidData, "too large"));
    }
    // Room is made for what arrives, not for what is announced.
    let mut b = Vec::new();
    from.take(n as u64).read_to_end(&mut b)?;
    if b.len() < n {
        return Err(ErrorKind::UnexpectedEof.into());
    }
    Ok(serde_json::from_slice(&b)?)
}

fn knock(inner: Arc<Inner>, config: Arc<ServerConfig>, tcp: TcpStream) {
    let Ok(IpAddr::V4(from)) = tcp.peer_addr().map(|a| a.ip()) else {
        return;
    };
    {
        let mut open = lock(&inner.open);
        let mine = open.iter().filter(|a| **a == from).count();
        if !address::near(&from) || open.len() >= AT_ONCE || mine >= FROM_ONE {
            return;
        }
        open.push(from);
    }
    let seat = Seat(inner, from);
    let _ = std::thread::Builder::new()
        .name("sync-device".into())
        .spawn(move || {
            // An error ends this one connection; there is nobody to tell.
            let _ = seat.0.talk(config, tcp);
        });
}

/// A connection's place. It is free again however the connection ends, also by a mistake in the program.
struct Seat(Arc<Inner>, Ipv4Addr);

impl Drop for Seat {
    fn drop(&mut self) {
        let mut open = lock(&self.0.open);
        if let Some(i) = open.iter().position(|a| *a == self.1) {
            open.swap_remove(i);
        }
    }
}

fn same(a: &[u8], b: &[u8]) -> bool {
    // Takes as long for a nearly right one as for a wrong one.
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |s, (x, y)| s | (x ^ y)) == 0
}

impl Inner {
    fn known(&self, id: &str) -> Option<Device> {
        lock(&self.devices).known(id).cloned()
    }

    fn remove(&self, id: &str) -> Result<(), String> {
        let mut d = lock(&self.devices);
        d.list.retain(|x| x.id != id);
        let saved = d.save();
        drop(d);
        self.handler.changed();
        saved
    }

    fn talk(&self, config: Arc<ServerConfig>, tcp: TcpStream) -> Io<()> {
        let _ = tcp.set_nodelay(true);
        let tls = ServerConnection::new(config).map_err(Error::other)?;
        let soon = Duration::from_secs(15);
        let mut line = StreamOwned::new(
            tls,
            Timed {
                tcp,
                until: Instant::now() + soon,
            },
        );
        let hello = read_frame(&mut line, FIRST)?;
        let id = line
            .conn
            .peer_certificates()
            .and_then(|c| c.first())
            .map(|c| fingerprint(c))
            .ok_or(ErrorKind::PermissionDenied)?;
        let answer = match self.known(&id) {
            Some(d) => {
                self.seen(&d.id);
                self.welcome(&d)
            }
            None => match self.pair(&id, &hello, &mut line) {
                Ok(d) => self.welcome(&d),
                Err(why) => {
                    line.sock.until = Instant::now() + soon;
                    write_frame(&mut line, &json!({ "no": why }))?;
                    return self.bye(line);
                }
            },
        };
        line.sock.until = Instant::now() + soon;
        write_frame(&mut line, &answer)?;
        loop {
            line.sock.until = Instant::now() + Duration::from_secs(120);
            let m = read_frame(&mut line, LARGEST)?;
            // It may have been removed in between.
            let Some(d) = self.known(&id) else {
                write_frame(&mut line, &json!({ "no": "unknown" }))?;
                return self.bye(line);
            };
            let a = match m["do"].as_str() {
                Some("ping") => json!({ "ok": true }),
                Some("leave") => {
                    let _ = self.remove(&id);
                    write_frame(&mut line, &json!({ "ok": true }))?;
                    return self.bye(line);
                }
                _ => self.handler.answer(&d, &m),
            };
            write_frame(&mut line, &a)?;
        }
    }

    /// Says goodbye, so that the other side knows nothing was cut off.
    fn bye(&self, mut line: Line) -> Io<()> {
        line.conn.send_close_notify();
        line.flush()
    }

    fn welcome(&self, d: &Device) -> Value {
        let at: Vec<String> = address::addresses().iter().map(|a| a.to_string()).collect();
        json!({ "ok": true, "name": self.name, "kind": "computer", "find": d.find, "at": at })
    }

    fn seen(&self, id: &str) {
        let mut l = lock(&self.devices);
        if let Some(d) = l.list.iter_mut().find(|d| d.id == id) {
            d.seen = now();
            let _ = l.save();
        }
        drop(l);
        self.handler.changed();
    }

    /// The secret from the screen first, then the owner's yes.
    fn pair(&self, id: &str, hello: &Value, line: &mut Line) -> Result<Device, &'static str> {
        let secret = B64
            .decode(hello["secret"].as_str().unwrap_or(""))
            .unwrap_or_default();
        {
            let mut offer = lock(&self.offer);
            let o = offer.as_mut().filter(|o| o.open()).ok_or("code")?;
            if !same(&secret, &o.secret) {
                o.wrong += 1;
                return Err("code");
            }
            *offer = None; // it works once
        }
        let (name, kind) = (
            clean(hello["name"].as_str().unwrap_or("")),
            if hello["kind"] == "computer" {
                "computer"
            } else {
                "phone"
            },
        );
        let number = self.number.fetch_add(1, Ordering::SeqCst);
        let (tell, told) = channel();
        lock(&self.waiting).insert(number, tell);
        // The phone hears that it is the owner's turn now.
        line.sock.until = Instant::now() + Duration::from_secs(10);
        let sent = write_frame(line, &json!({ "wait": true }));
        self.handler.asked(number, &name, kind);
        self.handler.changed();
        let yes = sent.is_ok() && told.recv_timeout(TO_DECIDE).unwrap_or(false);
        lock(&self.waiting).remove(&number);
        self.handler.changed();
        if !yes {
            return Err("refused");
        }
        let d = Device {
            id: id.into(),
            name,
            kind: kind.into(),
            added: now(),
            seen: now(),
            find: B64.encode(random::<32>().map_err(|_| "error")?),
        };
        lock(&self.devices).add(d.clone()).map_err(|_| "full")?;
        self.handler.changed();
        Ok(d)
    }
}

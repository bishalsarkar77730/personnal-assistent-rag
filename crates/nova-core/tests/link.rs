#![allow(clippy::unwrap_used)]
use std::future::Future;
use std::net::{Ipv4Addr, SocketAddr};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use futures_util::{SinkExt, StreamExt};
use nova_core::link::{Did, Host, Keys, Link, Order, PhonesView, Problem, Quick, Request, Tuning, pair_code};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, aws_lc_rs::default_provider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, DigitallySignedStruct, Error, SignatureScheme, SupportedProtocolVersion};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio::net::{TcpStream, UdpSocket};
use tokio::sync::Notify;
use tokio::time::{Instant, sleep, timeout};
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::{Error as WsError, Message};

const PATIENCE: Duration = Duration::from_secs(10);
const PHONE: &str = "0b9d7c52-6a4e-4a8f-9d57-3f1c2b7a9e10";
const OTHER: &str = "7d1f0a34-1c2b-4f6d-8e9a-aa55bb66cc77";

#[derive(Default)]
struct Pc {
    orders: Mutex<Vec<Order>>,
    views: Mutex<Vec<PhonesView>>,
    stop: Notify,
    may_view: AtomicBool,
    viewed: Mutex<Vec<(String, bool)>>,
}

impl Pc {
    fn has(&self, order: &Order) -> bool {
        self.orders.lock().unwrap().contains(order)
    }
    fn last_view(&self) -> PhonesView {
        self.views.lock().unwrap().last().unwrap().clone()
    }
}

impl Host for Pc {
    fn greeting(&self) -> Value {
        json!({ "messages": [{ "id": 1, "role": "assistant", "text": "Hello" }], "state": "idle", "confirm": null, "control": null, "system": { "cpu": 1.0 } })
    }
    fn order<'a>(&'a self, order: Order) -> Pin<Box<dyn Future<Output = Did> + Send + 'a>> {
        Box::pin(async move {
            self.orders.lock().unwrap().push(order.clone());
            match order {
                Order::Say(text) if text == "long" => self.stop.notified().await,
                Order::Say(text) if text == "fail" => return Did::failed("no"),
                Order::Stop => self.stop.notify_waiters(),
                Order::Do(Quick::VolumeUp) => return Did { value: Some(40), error: None },
                Order::OpenFile(path) if path.contains("missing") => return Did::failed("The file is gone."),
                _ => {}
            }
            Did::default()
        })
    }
    fn changed(&self, view: PhonesView) {
        self.views.lock().unwrap().push(view);
    }
    fn may_view(&self) -> bool {
        self.may_view.load(Ordering::SeqCst)
    }
    fn viewed(&self, phone: &str, on: bool) {
        self.viewed.lock().unwrap().push((phone.into(), on));
    }
}

struct Rig {
    link: Link,
    pc: Arc<Pc>,
    dir: tempfile::TempDir,
    keys: Keys,
}

fn tuning(keys: &Keys) -> Tuning {
    Tuning {
        ports: vec![0],
        discovery: 0,
        interface: Ipv4Addr::LOCALHOST,
        firewall: false,
        keys: keys.clone(),
        settle: Duration::ZERO,
        ..Tuning::default()
    }
}

fn build(dir: &tempfile::TempDir, pc: &Arc<Pc>, tuning: Tuning) -> Link {
    let host: Weak<dyn Host> = Arc::downgrade(&(pc.clone() as Arc<dyn Host>));
    Link::tuned(dir.path(), "1.0.0", host, tuning)
}

async fn rig_with(change: impl FnOnce(&mut Tuning)) -> Rig {
    let keys = Keys::Memory(Arc::default());
    let mut tuning = tuning(&keys);
    change(&mut tuning);
    let dir = tempfile::tempdir().unwrap();
    let pc = Arc::new(Pc::default());
    let link = build(&dir, &pc, tuning);
    link.enable(true);
    let rig = Rig { link, pc, dir, keys };
    rig.ready().await;
    rig
}

async fn rig() -> Rig {
    rig_with(|_| {}).await
}

impl Rig {
    async fn ready(&self) {
        until("the link listens", || self.link.discovery_port().is_some()).await;
    }
    fn address(&self) -> SocketAddr {
        (Ipv4Addr::LOCALHOST, self.link.view().port).into()
    }
    async fn phone(&self) -> Client {
        Client::connect(self.address(), &rustls::version::TLS13).await.unwrap()
    }
    async fn paired(&self, device: &str) -> (Client, String) {
        self.link.add_phone();
        let mut phone = self.phone().await;
        let code = phone.ask(device, "Pixel 8").await;
        until("the PC shows the request", || self.link.view().request.is_some()).await;
        assert_eq!(self.link.view().request, Some(Request { name: "Pixel 8".into(), code }));
        self.link.answer(true);
        let paired = phone.receive().await;
        assert_eq!(paired["t"], "paired");
        assert!(!paired["id"].as_str().unwrap().is_empty());
        assert_eq!(phone.receive().await["t"], "welcome");
        (phone, paired["token"].as_str().unwrap().to_owned())
    }
}

async fn until(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !done() {
        assert!(Instant::now() < deadline, "waited too long until {what}");
        sleep(Duration::from_millis(5)).await;
    }
}

#[derive(Debug)]
struct Certificate {
    provider: Arc<CryptoProvider>,
    seen: Mutex<Vec<u8>>,
}

impl ServerCertVerifier for Certificate {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, Error> {
        *self.seen.lock().unwrap() = end_entity.to_vec();
        Ok(ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls12_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }
    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        verify_tls13_signature(message, cert, dss, &self.provider.signature_verification_algorithms)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider.signature_verification_algorithms.supported_schemes()
    }
}

struct Client {
    socket: WebSocketStream<TlsStream<TcpStream>>,
    fingerprint: [u8; 32],
}

fn sha(bytes: &[u8]) -> [u8; 32] {
    Sha256::digest(bytes).into()
}

impl Client {
    async fn open(address: SocketAddr, version: &'static SupportedProtocolVersion, path: &str) -> Result<Self, WsError> {
        let provider = Arc::new(default_provider());
        let pin = Arc::new(Certificate { provider: provider.clone(), seen: Mutex::default() });
        let config = ClientConfig::builder_with_provider(provider)
            .with_protocol_versions(&[version])
            .unwrap()
            .dangerous()
            .with_custom_certificate_verifier(pin.clone())
            .with_no_client_auth();
        let tcp = TcpStream::connect(address).await?;
        let tls = TlsConnector::from(Arc::new(config)).connect(ServerName::try_from("nova.local").unwrap(), tcp).await?;
        let (socket, _) = tokio_tungstenite::client_async(format!("wss://{address}{path}"), tls).await?;
        let fingerprint = sha(&pin.seen.lock().unwrap());
        Ok(Self { socket, fingerprint })
    }

    async fn connect(address: SocketAddr, version: &'static SupportedProtocolVersion) -> Result<Self, WsError> {
        Self::open(address, version, "/nova").await
    }

    async fn send(&mut self, value: Value) {
        self.socket.send(Message::text(value.to_string())).await.unwrap();
    }

    async fn try_receive(&mut self) -> Option<Value> {
        loop {
            match timeout(PATIENCE, self.socket.next()).await.expect("the PC said nothing") {
                Some(Ok(Message::Text(text))) => return Some(serde_json::from_str(&text).unwrap()),
                Some(Ok(Message::Close(_)) | Err(_)) | None => return None,
                Some(Ok(_)) => {}
            }
        }
    }

    async fn receive(&mut self) -> Value {
        self.try_receive().await.expect("the PC closed the connection")
    }

    async fn denied(&mut self) -> String {
        let answer = self.receive().await;
        assert_eq!(answer["t"], "denied", "{answer}");
        assert!(self.try_receive().await.is_none(), "the PC closes after it denied");
        answer["reason"].as_str().unwrap().to_owned()
    }

    async fn ask(&mut self, device: &str, name: &str) -> String {
        let own = sha(device.as_bytes());
        self.send(json!({ "t": "pair", "v": 1, "device": device, "name": name, "commit": STANDARD.encode(sha(&own)) })).await;
        let answer = self.receive().await;
        assert_eq!(answer["t"], "pair_nonce", "{answer}");
        let theirs: [u8; 32] = STANDARD.decode(answer["nonce"].as_str().unwrap()).unwrap().try_into().unwrap();
        self.send(json!({ "t": "pair_reveal", "nonce": STANDARD.encode(own) })).await;
        pair_code(&self.fingerprint, &own, &theirs)
    }

    async fn hello(&mut self, device: &str, token: &str) {
        self.send(json!({ "t": "hello", "v": 1, "device": device, "token": token })).await;
    }
}

#[test]
fn the_code_is_the_same_as_on_the_phone() {
    let bytes = |from: u8| std::array::from_fn::<u8, 32, _>(|i| from + u8::try_from(i).unwrap());
    let (certificate, phone, pc) = (bytes(0), bytes(0x20), bytes(0x40));
    assert_eq!(STANDARD.encode(sha(&phone)), "ctu3M2x2eAAj+D2kw1Xy7uqFczsT00d2l5F3kMEikIQ=");
    assert_eq!(pair_code(&certificate, &phone, &pc), "292114");
    let text = "4604c5d20e55123a9b70979c71b7aad47658ee6547c1384e1c9459523d790df6";
    let pc = std::array::from_fn(|i| u8::from_str_radix(&text[i * 2..i * 2 + 2], 16).unwrap());
    assert_eq!(pair_code(&certificate, &phone, &pc), "000134");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_is_added_once_and_comes_back_by_itself() {
    let rig = rig().await;
    let (phone, token) = rig.paired(PHONE).await;
    let view = rig.link.view();
    assert_eq!((view.devices.len(), view.devices[0].connected, view.adding_until, view.request), (1, true, None, None));
    assert_eq!(rig.link.connected(), 1);
    let file = std::fs::read_to_string(rig.dir.path().join("phones.json")).unwrap();
    assert!(!file.contains(&token) && file.contains("Pixel 8"));
    drop(phone);
    until("the phone is gone", || rig.link.connected() == 0).await;
    until("the UI heard it", || !rig.pc.last_view().devices[0].connected).await;

    let mut phone = Client::connect(rig.address(), &rustls::version::TLS12).await.unwrap();
    phone.hello(PHONE, &token).await;
    let welcome = phone.receive().await;
    assert_eq!((&welcome["t"], &welcome["version"], &welcome["state"]), (&json!("welcome"), &json!("1.0.0"), &json!("idle")));
    assert_eq!(welcome["messages"][0]["text"], "Hello");
    assert_eq!(welcome["name"], json!(rig.link.view().name));
    assert!(rig.link.view().devices[0].last_seen.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn paired_phones_survive_a_restart_but_not_a_new_key() {
    let first = rig().await;
    let (phone, token) = first.paired(PHONE).await;
    let fingerprint = phone.fingerprint;
    drop(phone);
    let Rig { link, pc, dir, keys } = first;
    drop(link);

    let link = build(&dir, &pc, tuning(&keys));
    assert_eq!(link.view().devices.len(), 1);
    assert!(!link.view().enabled);
    link.enable(true);
    let second = Rig { link, pc, dir, keys };
    second.ready().await;
    let mut phone = second.phone().await;
    assert_eq!(phone.fingerprint, fingerprint);
    phone.hello(PHONE, &token).await;
    assert_eq!(phone.receive().await["t"], "welcome");
    let Rig { link, pc, dir, .. } = second;
    drop(link);

    let keys = Keys::Memory(Arc::new(parking_lot::Mutex::new(Some("damaged".into()))));
    let link = build(&dir, &pc, tuning(&keys));
    link.enable(true);
    let third = Rig { link, pc, dir, keys };
    third.ready().await;
    assert!(third.link.view().devices.is_empty());
    let mut phone = third.phone().await;
    assert_ne!(phone.fingerprint, fingerprint);
    phone.hello(PHONE, &token).await;
    assert_eq!(phone.denied().await, "unknown");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_changes_its_number_is_turned_away() {
    let rig = rig().await;
    rig.link.add_phone();
    let mut phone = rig.phone().await;
    phone.send(json!({ "t": "pair", "v": 1, "device": PHONE, "name": "x", "commit": STANDARD.encode(sha(b"one")) })).await;
    assert_eq!(phone.receive().await["t"], "pair_nonce");
    phone.send(json!({ "t": "pair_reveal", "nonce": STANDARD.encode(sha(b"two")) })).await;
    assert_eq!(phone.denied().await, "bad");
    assert!(rig.link.view().request.is_none() && rig.link.view().devices.is_empty());
    assert!(rig.pc.views.lock().unwrap().iter().all(|v| v.request.is_none()));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_user_can_say_no() {
    let rig = rig().await;
    rig.link.add_phone();
    let mut phone = rig.phone().await;
    phone.ask(PHONE, "  \u{202e}Evil\n\u{0007}  ").await;
    until("the PC shows the request", || rig.link.view().request.is_some()).await;
    assert_eq!(rig.link.view().request.unwrap().name, "Evil");
    rig.link.answer(false);
    assert_eq!(phone.denied().await, "refused");
    assert!(rig.link.view().request.is_none() && rig.link.view().devices.is_empty());
    assert!(rig.link.view().adding_until.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_yes_that_comes_too_fast_to_have_compared_the_code_does_not_count() {
    let rig = rig_with(|t| t.settle = Duration::from_millis(300)).await;
    rig.link.add_phone();
    let mut phone = rig.phone().await;
    phone.ask(PHONE, "Pixel 8").await;
    until("the PC shows the request", || rig.link.view().request.is_some()).await;
    rig.link.answer(true);
    assert!(rig.link.view().request.is_some());
    sleep(Duration::from_millis(320)).await;
    rig.link.answer(true);
    assert_eq!(phone.receive().await["t"], "paired");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_nobody_answers_ends() {
    let rig = rig_with(|t| t.answer = Duration::from_millis(200)).await;
    rig.link.add_phone();
    let mut phone = rig.phone().await;
    phone.ask(PHONE, "Pixel 8").await;
    assert_eq!(phone.denied().await, "timeout");
    assert!(rig.link.view().request.is_none());
    rig.link.answer(true);
    assert!(rig.link.view().devices.is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_goes_away_with_its_phone_or_with_cancel() {
    let rig = rig().await;
    rig.link.add_phone();
    let mut phone = rig.phone().await;
    phone.ask(PHONE, "Pixel 8").await;
    until("the PC shows the request", || rig.link.view().request.is_some()).await;
    drop(phone);
    until("the request is gone", || rig.link.view().request.is_none()).await;
    until("the UI heard it", || rig.pc.last_view().request.is_none()).await;

    let mut phone = rig.phone().await;
    phone.ask(PHONE, "Pixel 8").await;
    until("the PC shows the request", || rig.link.view().request.is_some()).await;
    rig.link.cancel_add();
    assert_eq!(phone.denied().await, "closed");
    assert_eq!((rig.link.view().request, rig.link.view().adding_until), (None, None));
}

#[tokio::test(flavor = "multi_thread")]
async fn phones_are_added_only_while_the_window_is_open() {
    let rig = rig_with(|t| t.window = Duration::from_millis(300)).await;
    let pair = json!({ "t": "pair", "v": 1, "device": PHONE, "name": "x", "commit": STANDARD.encode(sha(b"one")) });
    let mut phone = rig.phone().await;
    phone.send(pair.clone()).await;
    assert_eq!(phone.denied().await, "closed");
    rig.link.add_phone();
    assert!(rig.pc.last_view().adding_until.is_some());
    until("the window closes by itself", || rig.pc.last_view().adding_until.is_none()).await;
    let mut phone = rig.phone().await;
    phone.send(pair).await;
    assert_eq!(phone.denied().await, "closed");
}

#[tokio::test(flavor = "multi_thread")]
async fn one_phone_at_a_time_can_ask() {
    let rig = rig().await;
    rig.link.add_phone();
    let mut first = rig.phone().await;
    first.ask(PHONE, "First").await;
    let mut second = rig.phone().await;
    second.send(json!({ "t": "pair", "v": 1, "device": OTHER, "name": "Second", "commit": STANDARD.encode(sha(b"one")) })).await;
    assert_eq!(second.denied().await, "busy");
    until("the PC shows the request", || rig.link.view().request.is_some()).await;
    assert_eq!(rig.link.view().request.unwrap().name, "First");
    rig.link.answer(true);
    assert_eq!(first.receive().await["t"], "paired");
}

#[tokio::test(flavor = "multi_thread")]
async fn bad_first_messages_are_refused() {
    let rig = rig().await;
    rig.link.add_phone();
    let commit = STANDARD.encode(sha(b"one"));
    for (message, reason) in [
        (json!({ "t": "hello", "v": 2, "device": PHONE, "token": "" }), "version"),
        (json!({ "t": "pair", "v": 9 }), "version"),
        (json!({ "t": "say", "text": "open the door" }), "bad"),
        (json!({ "t": "pair", "v": 1, "device": "../x", "name": "x", "commit": commit }), "bad"),
        (json!({ "t": "pair", "v": 1, "device": PHONE, "name": "x", "commit": "short" }), "bad"),
        (json!([1]), "bad"),
        (json!({ "t": "hello", "v": 1, "device": PHONE, "token": commit }), "unknown"),
    ] {
        let mut phone = rig.phone().await;
        phone.send(message.clone()).await;
        assert_eq!(phone.denied().await, reason, "{message}");
    }
    assert!(rig.pc.orders.lock().unwrap().is_empty());
    let wrong = Client::open(rig.address(), &rustls::version::TLS13, "/other").await;
    assert!(matches!(wrong, Err(WsError::Http(answer)) if answer.status() == 404));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_removed_phone_is_cut_off_at_once() {
    let rig = rig().await;
    let (mut phone, token) = rig.paired(PHONE).await;
    rig.link.remove(PHONE).unwrap();
    assert_eq!(rig.link.connected(), 0);
    assert!(rig.link.view().devices.is_empty());
    assert_eq!(phone.denied().await, "unknown");
    assert!(!std::fs::read_to_string(rig.dir.path().join("phones.json")).unwrap().contains(PHONE));
    let mut phone = rig.phone().await;
    phone.hello(PHONE, &token).await;
    assert_eq!(phone.denied().await, "unknown");
    rig.link.remove("nobody").unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_screen_is_shown_only_with_permission_and_the_pc_can_stop_it() {
    let rig = rig().await;
    let (mut phone, _) = rig.paired(PHONE).await;
    phone.send(json!({ "t": "screen_open" })).await;
    assert_eq!(phone.receive().await, json!({ "t": "screen_off", "why": "not_allowed" }));
    assert!(rig.pc.viewed.lock().unwrap().is_empty());

    rig.pc.may_view.store(true, Ordering::SeqCst);
    phone.send(json!({ "t": "screen_open", "monitor": 0 })).await;
    let shown = phone.receive().await;
    assert!(shown["t"] == "screen_on" || shown["why"] == "hidden", "{shown}");
    until("the PC knows who is watching", || rig.pc.viewed.lock().unwrap().last().is_some_and(|(_, on)| *on)).await;
    rig.link.stop_viewing();
    loop {
        let next = phone.receive().await;
        if next["why"] == "stopped" {
            break;
        }
        assert_ne!(next["t"], "screen_off", "{next}");
    }
    until("nobody is watching", || rig.pc.viewed.lock().unwrap().last().is_some_and(|(_, on)| !*on)).await;

    phone.send(json!({ "t": "screen_open" })).await;
    until("the phone watches again", || rig.pc.viewed.lock().unwrap().last().is_some_and(|(_, on)| *on)).await;
    drop(phone);
    until("leaving ends it", || rig.pc.viewed.lock().unwrap().last().is_some_and(|(_, on)| !*on)).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_connection_replaces_the_old_one() {
    let rig = rig().await;
    let (mut old, token) = rig.paired(PHONE).await;
    let mut new = rig.phone().await;
    new.hello(PHONE, &token).await;
    assert_eq!(new.receive().await["t"], "welcome");
    assert!(old.try_receive().await.is_none());
    sleep(Duration::from_millis(50)).await;
    assert_eq!(rig.link.connected(), 1);
    assert!(rig.link.view().devices[0].connected);
}

#[tokio::test(flavor = "multi_thread")]
async fn events_arrive_in_order_and_private_ones_stay_here() {
    let rig = rig().await;
    let (mut phone, _) = rig.paired(PHONE).await;
    rig.link.publish(&json!({ "type": "settings", "settings": { "city": "home" } }));
    rig.link.publish(&json!({ "type": "message", "message": { "id": 7, "text": "" } }));
    for n in 0..200 {
        rig.link.publish(&json!({ "type": "delta", "id": 7, "text": n.to_string() }));
    }
    rig.link.publish(&json!({ "type": "done", "message": { "id": 7, "text": "all" } }));
    assert_eq!(phone.receive().await, json!({ "t": "event", "event": { "type": "message", "message": { "id": 7, "text": "" } } }));
    for n in 0..200 {
        assert_eq!(phone.receive().await["event"]["text"], n.to_string());
    }
    assert_eq!(phone.receive().await["event"]["type"], "done");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_stops_reading_is_brought_up_to_date_later() {
    let rig = rig().await;
    let (mut phone, _) = rig.paired(PHONE).await;
    let padding = "x".repeat(2000);
    for n in 0..20_000 {
        rig.link.publish(&json!({ "type": "delta", "id": n, "text": padding }));
        if n % 100 == 0 {
            sleep(Duration::from_millis(1)).await;
        }
    }
    rig.link.publish(&json!({ "type": "state", "state": "idle" }));
    phone.send(json!({ "t": "do", "action": "volume_up" })).await;
    let (mut texts, mut welcomed, mut told) = (0, false, false);
    while !(welcomed && told) {
        let message = phone.receive().await;
        welcomed |= message["t"] == "welcome";
        told |= message["t"] == "did";
        texts += 1;
    }
    assert!(texts < 15_000, "{texts} messages were kept for a phone that did not read");
    loop {
        rig.link.publish(&json!({ "type": "cleared" }));
        if phone.receive().await["event"]["type"] == "cleared" {
            break;
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn orders_reach_nova_and_the_buttons_answer() {
    let rig = rig().await;
    let (mut phone, _) = rig.paired(PHONE).await;
    phone.send(json!({ "t": "from_the_future" })).await;
    phone.send(json!({ "t": "do", "action": "volume_up" })).await;
    assert_eq!(phone.receive().await, json!({ "t": "did", "action": "volume_up", "value": 40, "error": null }));
    phone.send(json!({ "t": "do", "action": "self_destruct" })).await;
    let answer = phone.receive().await;
    assert!(answer["action"] == "self_destruct" && answer["error"].is_string());
    phone.send(json!({ "t": "open_file", "path": "C:\\a.pdf" })).await;
    assert_eq!(phone.receive().await, json!({ "t": "did", "action": "open_file", "value": null, "error": null }));
    phone.send(json!({ "t": "open_file", "path": "C:\\missing.pdf" })).await;
    assert_eq!(phone.receive().await, json!({ "t": "did", "action": "open_file", "value": null, "error": "The file is gone." }));
    phone.send(json!({ "t": "answer", "yes": true })).await;
    phone.send(json!({ "t": "say", "text": "fail" })).await;
    let answer = phone.receive().await;
    assert!(answer["action"] == "say" && answer["error"] == "no");
    phone.send(json!({ "t": "say", "text": "y".repeat(8001) })).await;
    assert!(phone.receive().await["error"].is_string());
    let orders = rig.pc.orders.lock().unwrap().clone();
    let expected = [
        Order::Do(Quick::VolumeUp),
        Order::OpenFile("C:\\a.pdf".into()),
        Order::OpenFile("C:\\missing.pdf".into()),
        Order::Answer(true),
        Order::Say("fail".into()),
    ];
    assert!(orders == expected);
}

#[tokio::test(flavor = "multi_thread")]
async fn stop_gets_through_while_nova_is_busy_with_a_long_request() {
    let rig = rig().await;
    let (mut phone, _) = rig.paired(PHONE).await;
    for _ in 0..16 {
        phone.send(json!({ "t": "say", "text": "long" })).await;
    }
    phone.send(json!({ "t": "say", "text": "one more" })).await;
    let answer = phone.receive().await;
    assert!(answer["action"] == "say" && answer["error"].is_string());
    until("the long requests run", || rig.pc.orders.lock().unwrap().len() == 16).await;
    phone.send(json!({ "t": "stop" })).await;
    phone.send(json!({ "t": "say", "text": "after" })).await;
    until("stop arrived", || rig.pc.has(&Order::Stop)).await;
    let mut tries = 0;
    while !(rig.pc.has(&Order::Say("after".into())) || rig.pc.has(&Order::Say("again".into()))) {
        phone.send(json!({ "t": "say", "text": "again" })).await;
        sleep(Duration::from_millis(20)).await;
        tries += 1;
        assert!(tries < 100, "there is room again after stop");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn orders_keep_their_order() {
    let rig = rig().await;
    let (mut phone, _) = rig.paired(PHONE).await;
    for n in 0..50 {
        phone.socket.feed(Message::text(json!({ "t": "stop" }).to_string())).await.unwrap();
        phone.socket.feed(Message::text(json!({ "t": "say", "text": n.to_string() }).to_string())).await.unwrap();
        phone.socket.flush().await.unwrap();
        until("both arrived", || rig.pc.orders.lock().unwrap().len() == (n + 1) * 2).await;
    }
    let expected: Vec<Order> = (0..50).flat_map(|n| [Order::Stop, Order::Say(n.to_string())]).collect();
    assert!(*rig.pc.orders.lock().unwrap() == expected);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_goes_on_when_the_phone_leaves() {
    let rig = rig().await;
    let (mut phone, _) = rig.paired(PHONE).await;
    phone.send(json!({ "t": "say", "text": "open youtube" })).await;
    phone.socket.close(None).await.unwrap();
    until("the request ran", || rig.pc.has(&Order::Say("open youtube".into()))).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_frame_that_is_too_large_ends_the_connection() {
    let rig = rig().await;
    let (mut phone, _) = rig.paired(PHONE).await;
    let _ = phone.socket.send(Message::text(json!({ "t": "say", "text": "z".repeat(70_000) }).to_string())).await;
    assert!(phone.try_receive().await.is_none());
    until("the phone is gone", || rig.link.connected() == 0).await;
    let mut stranger = rig.phone().await;
    let _ = stranger.socket.send(Message::text("z".repeat(70_000))).await;
    let _ = stranger.try_receive().await;
    assert!(rig.pc.orders.lock().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn guessing_tokens_shuts_the_door() {
    let rig = rig().await;
    let (mut owner, _) = rig.paired(PHONE).await;
    for n in 0..5u8 {
        let mut phone = rig.phone().await;
        phone.hello(PHONE, &STANDARD.encode([n; 32])).await;
        assert_eq!(phone.denied().await, "unknown");
    }
    assert!(Client::connect(rig.address(), &rustls::version::TLS13).await.is_err());
    owner.send(json!({ "t": "do", "action": "mute" })).await;
    assert_eq!(owner.receive().await["action"], "mute");
}

#[tokio::test(flavor = "multi_thread")]
async fn silent_strangers_are_few_and_do_not_stay() {
    let rig = rig_with(|t| t.handshake = Duration::from_millis(700)).await;
    let mut silent = Vec::new();
    for _ in 0..4 {
        silent.push(TcpStream::connect(rig.address()).await.unwrap());
    }
    sleep(Duration::from_millis(100)).await;
    assert!(Client::connect(rig.address(), &rustls::version::TLS13).await.is_err());
    sleep(Duration::from_millis(800)).await;
    let mut phone = rig.phone().await;
    assert!(phone.try_receive().await.is_none(), "no first message, no connection");
}

#[tokio::test(flavor = "multi_thread")]
async fn both_sides_answer_pings_and_a_dead_phone_is_dropped() {
    let rig = rig_with(|t| {
        t.ping = Duration::from_millis(100);
        t.dead = Duration::from_millis(500);
    })
    .await;
    let (mut phone, _) = rig.paired(PHONE).await;
    phone.socket.send(Message::Ping("here".into())).await.unwrap();
    let (mut pinged, mut answered) = (0, false);
    let started = Instant::now();
    while started.elapsed() < Duration::from_millis(900) {
        match timeout(PATIENCE, phone.socket.next()).await.unwrap().unwrap().unwrap() {
            Message::Ping(_) => pinged += 1,
            Message::Pong(text) => answered |= text.as_ref() == b"here",
            _ => {}
        }
    }
    assert!(answered && pinged >= 5, "{pinged}");
    assert_eq!(rig.link.connected(), 1);
    until("the silent phone is dropped", || rig.link.connected() == 0).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn phones_find_this_pc() {
    let rig = rig().await;
    let (_phone, _) = rig.paired(PHONE).await;
    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).await.unwrap();
    let to = (Ipv4Addr::LOCALHOST, rig.link.discovery_port().unwrap());
    for noise in ["NOVA?2", "NOVA?1 ", "", "GET / HTTP/1.1"] {
        socket.send_to(noise.as_bytes(), to).await.unwrap();
    }
    socket.send_to(&[7; 500], to).await.unwrap();
    socket.send_to(b"NOVA?1", to).await.unwrap();
    let mut buffer = [0; 1024];
    let (length, _) = timeout(PATIENCE, socket.recv_from(&mut buffer)).await.unwrap().unwrap();
    let answer: Value = serde_json::from_slice(&buffer[..length]).unwrap();
    let view = rig.link.view();
    assert_eq!((&answer["nova"], &answer["name"], &answer["port"]), (&json!(1), &json!(view.name), &json!(view.port)));
    assert!(answer["id"].as_str().unwrap().len() >= 16);
    assert!(timeout(Duration::from_millis(200), socket.recv_from(&mut buffer)).await.is_err(), "only one answer");
}

#[tokio::test(flavor = "multi_thread")]
async fn turning_it_off_closes_everything_and_frees_the_port() {
    let port = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap().local_addr().unwrap().port();
    let rig = rig_with(|t| t.ports = vec![port]).await;
    let (mut phone, token) = rig.paired(PHONE).await;
    rig.link.add_phone();
    rig.link.enable(false);
    let view = rig.link.view();
    assert_eq!((view.enabled, view.adding_until, view.devices[0].connected), (false, None, false));
    assert!(phone.try_receive().await.is_none());
    until("the port is free", || std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, port)).is_ok()).await;
    rig.link.add_phone();
    assert!(rig.link.view().adding_until.is_none());
    for _ in 0..5 {
        rig.link.enable(true);
        rig.link.enable(false);
    }
    rig.link.enable(true);
    rig.ready().await;
    assert_eq!(rig.link.view().port, port);
    assert_ne!(rig.link.view().problem, Some(Problem::Port));
    let mut phone = rig.phone().await;
    phone.hello(PHONE, &token).await;
    assert_eq!(phone.receive().await["t"], "welcome");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_busy_port_is_reported_and_tried_again() {
    let taken = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    let port = taken.local_addr().unwrap().port();
    let keys = Keys::Memory(Arc::default());
    let dir = tempfile::tempdir().unwrap();
    let pc = Arc::new(Pc::default());
    let link = build(&dir, &pc, Tuning { ports: vec![port], ..tuning(&keys) });
    link.enable(true);
    until("the problem is reported", || pc.last_view().problem == Some(Problem::Port)).await;
    drop(taken);
    link.enable(true);
    let rig = Rig { link, pc, dir, keys };
    rig.ready().await;
    let _phone = rig.phone().await;
}

#[test]
fn the_view_has_the_agreed_shape() {
    let runtime = tokio::runtime::Runtime::new().unwrap();
    runtime.block_on(async {
        let rig = rig().await;
        let (_phone, _) = rig.paired(PHONE).await;
        let view = serde_json::to_value(rig.link.view()).unwrap();
        for field in ["enabled", "name", "addresses", "port", "adding_until", "problem", "devices", "request"] {
            assert!(view.get(field).is_some(), "{field}");
        }
        assert_eq!(view["devices"][0]["id"], PHONE);
        assert!(view["devices"][0]["added"].as_i64().unwrap() > 1_700_000_000_000);
        assert_eq!(
            serde_json::to_value([Problem::Firewall, Problem::Port, Problem::NoNetwork]).unwrap(),
            json!(["firewall", "port", "no_network"])
        );
    });
}

use std::io;
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use futures_util::{FutureExt, SinkExt, Stream, StreamExt};
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::{Semaphore, mpsc, watch};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::{Instant, MissedTickBehavior, interval_at, sleep, sleep_until, timeout, timeout_at};
use tokio_rustls::TlsAcceptor;
use tokio_rustls::server::TlsStream;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::handshake::server::{ErrorResponse, Request, Response};
use tokio_tungstenite::tungstenite::http::StatusCode;
use tokio_tungstenite::tungstenite::protocol::WebSocketConfig;
use tokio_tungstenite::tungstenite::{Bytes, Error, Message};

use super::identity::{self, Identity};
use super::outbox::{End, Out, Outbox};
use super::wire::{self, FromPhone, Reason, ToPhone};
use crate::remote::{Remote, Shown, Viewer};

use super::{Core, Did, Door, Order, Problem, Quick, Verdict, firewall, net};

const PATH: &str = "/nova";
const MAX_FRAME: usize = 64 * 1024;
const LOOK: Duration = Duration::from_secs(10);
const RETRY: Duration = Duration::from_secs(30);
const PAUSE: Duration = Duration::from_millis(200);
const GOODBYE: Duration = Duration::from_secs(1);
const MAX_FAILURES: u32 = 10;
const MAX_ORDERS: usize = 16;
const MAX_QUEUED: usize = 64;
const MAX_ANSWERS_PER_SECOND: u32 = 20;
const QUESTION: &[u8] = b"NOVA?1";
const BUSY: &str = "Nova is still busy with your last requests.";

type Socket = WebSocketStream<TlsStream<TcpStream>>;

enum Refusal {
    Denied(Reason),
    Gone,
}

pub async fn run(core: Arc<Core>, mut stopped: watch::Receiver<bool>, previous: Option<JoinHandle<()>>) {
    if let Some(previous) = previous {
        let _ = previous.await;
    }
    let mut phones = JoinSet::new();
    tokio::select! {
        _ = stopped.wait_for(|stop| *stop) => {}
        () = listen(&core, &mut phones) => {}
        () = watch_clock(&core) => {}
        () = watch_network(&core) => {}
    }
    if timeout(GOODBYE, async { while phones.join_next().await.is_some() {} }).await.is_err() {
        phones.shutdown().await;
    }
}

async fn watch_clock(core: &Core) {
    loop {
        match core.tidy_window() {
            Some(until) => tokio::select! {
                () = sleep_until(until.into()) => {}
                () = core.clock.notified() => {}
            },
            None => core.clock.notified().await,
        }
    }
}

async fn watch_network(core: &Core) {
    loop {
        core.look_at_network();
        sleep(LOOK).await;
    }
}

async fn listen(core: &Arc<Core>, phones: &mut JoinSet<()>) {
    loop {
        match prepare(core).await {
            Ok((identity, listener, port)) => {
                {
                    let mut state = core.state.lock();
                    if state.enabled {
                        state.port = Some(port);
                        state.problem = None;
                    }
                }
                tracing::info!(port, "phone link is listening");
                core.announce();
                tokio::select! {
                    () = accept(core, &identity, listener, phones) => {}
                    () = discover(core, port) => {}
                }
                tracing::warn!("phone link lost its port, opening it again");
                sleep(PAUSE).await;
            }
            Err(problem) => {
                core.set_problem(Some(problem));
                tokio::select! {
                    () = sleep(RETRY) => {}
                    () = core.recheck.notified() => {}
                }
            }
        }
    }
}

async fn prepare(core: &Arc<Core>) -> Result<(Identity, TcpListener, u16), Problem> {
    if core.tuning.firewall {
        let open = tokio::task::spawn_blocking(|| std::env::current_exe().is_ok_and(|exe| firewall::is_open(&exe))).await;
        if !open.unwrap_or(false) {
            return Err(Problem::Firewall);
        }
    }
    let shared = core.clone();
    let identity = tokio::task::spawn_blocking(move || {
        let identity = Identity::open(&shared.tuning.keys)?;
        shared.adopt(&identity.fingerprint)?;
        anyhow::Ok(identity)
    });
    let identity = match identity.await {
        Ok(Ok(identity)) => identity,
        Ok(Err(e)) => {
            tracing::error!(error = %format!("{e:#}"), "the phone link has no usable key");
            return Err(Problem::Key);
        }
        Err(_) => return Err(Problem::Key),
    };
    for port in &core.tuning.ports {
        if let Ok(listener) = TcpListener::bind((core.tuning.interface, *port)).await
            && let Ok(address) = listener.local_addr()
        {
            return Ok((identity, listener, address.port()));
        }
    }
    tracing::warn!("no free port for the phone link");
    Err(Problem::Port)
}

async fn accept(core: &Arc<Core>, identity: &Identity, listener: TcpListener, phones: &mut JoinSet<()>) {
    let acceptor = TlsAcceptor::from(identity.tls.clone());
    let mut failures = 0;
    while failures < MAX_FAILURES {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((tcp, peer)) => {
                    failures = 0;
                    if net::is_private(peer.ip()) && let Some(door) = core.enter(peer.ip()) {
                        phones.spawn(serve(core.clone(), acceptor.clone(), identity.fingerprint, tcp, door));
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::ConnectionReset => {}
                Err(_) => {
                    failures += 1;
                    sleep(PAUSE).await;
                }
            },
            Some(_) = phones.join_next(), if !phones.is_empty() => {}
        }
    }
}

async fn discover(core: &Arc<Core>, port: u16) {
    let mut warned = false;
    loop {
        match UdpSocket::bind((core.tuning.interface, core.tuning.discovery)).await {
            Ok(socket) => {
                core.state.lock().discovery = socket.local_addr().ok().map(|a| a.port());
                answer_questions(core, &socket, port).await;
            }
            Err(_) if !warned => {
                warned = true;
                tracing::warn!("phones cannot find this PC by themselves, the discovery port is in use");
            }
            Err(_) => {}
        }
        sleep(RETRY).await;
    }
}

async fn answer_questions(core: &Core, socket: &UdpSocket, port: u16) {
    let reply = serde_json::json!({ "nova": 1, "id": core.state.lock().book.id, "name": core.name, "port": port }).to_string();
    let mut buffer = [0; 64];
    let mut failures = 0;
    let mut second = Instant::now();
    let mut answered = 0;
    while failures < MAX_FAILURES {
        match socket.recv_from(&mut buffer).await {
            Ok((length, from)) => {
                failures = 0;
                if second.elapsed() >= Duration::from_secs(1) {
                    second = Instant::now();
                    answered = 0;
                }
                if buffer[..length] == *QUESTION && net::is_private(from.ip()) && answered < MAX_ANSWERS_PER_SECOND {
                    answered += 1;
                    let _ = socket.send_to(reply.as_bytes(), from).await;
                }
            }
            Err(e) if e.kind() == io::ErrorKind::ConnectionReset || e.raw_os_error() == Some(net::MESSAGE_TOO_LONG) => {}
            Err(_) => {
                failures += 1;
                sleep(PAUSE).await;
            }
        }
    }
}

async fn serve(core: Arc<Core>, acceptor: TlsAcceptor, fingerprint: [u8; 32], tcp: TcpStream, door: Door) {
    let _ = tcp.set_nodelay(true);
    let deadline = Instant::now() + core.tuning.handshake;
    let Ok(Ok(mut socket)) = timeout_at(deadline, open(acceptor, tcp)).await else {
        return;
    };
    let first = match timeout_at(deadline, next(&mut socket)).await {
        Ok(Ok(first)) => first,
        Ok(Err(Refusal::Denied(reason))) => return farewell(socket, Some(reason)).await,
        Ok(Err(Refusal::Gone)) | Err(_) => return farewell(socket, None).await,
    };
    let device = match first {
        FromPhone::Hello { v, .. } | FromPhone::Pair { v, .. } if v != wire::VERSION => Err(Refusal::Denied(Reason::Version)),
        FromPhone::Hello { device, token, .. } => {
            if wire::decode(&token).is_some_and(|token| core.knows(&device, &token)) {
                Ok(device)
            } else {
                door.strike();
                Err(Refusal::Denied(Reason::Unknown))
            }
        }
        FromPhone::Pair { device, name, commit, .. } => pair(&core, &mut socket, &door, fingerprint, device, &name, &commit).await,
        _ => Err(Refusal::Denied(Reason::Bad)),
    };
    drop(door);
    match device {
        Ok(device) => session(core, socket, device).await,
        Err(Refusal::Denied(reason)) => farewell(socket, Some(reason)).await,
        Err(Refusal::Gone) => {}
    }
}

async fn open(acceptor: TlsAcceptor, tcp: TcpStream) -> Result<Socket> {
    let tls = acceptor.accept(tcp).await?;
    let limits = WebSocketConfig::default().max_message_size(Some(MAX_FRAME)).max_frame_size(Some(MAX_FRAME));
    Ok(tokio_tungstenite::accept_hdr_async_with_config(tls, check_path, Some(limits)).await?)
}

fn check_path(request: &Request, response: Response) -> Result<Response, ErrorResponse> {
    if request.uri().path() == PATH {
        return Ok(response);
    }
    let mut refused = ErrorResponse::new(None);
    *refused.status_mut() = StatusCode::NOT_FOUND;
    Err(refused)
}

async fn next(socket: &mut Socket) -> Result<FromPhone, Refusal> {
    loop {
        match socket.next().await {
            Some(Ok(Message::Text(text))) => return serde_json::from_str(&text).map_err(|_| Refusal::Denied(Reason::Bad)),
            Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
            Some(Ok(Message::Binary(_))) => return Err(Refusal::Denied(Reason::Bad)),
            _ => return Err(Refusal::Gone),
        }
    }
}

async fn send(socket: &mut Socket, message: Message) -> Result<(), Refusal> {
    match timeout(GOODBYE * 5, socket.send(message)).await {
        Ok(Ok(())) => Ok(()),
        _ => Err(Refusal::Gone),
    }
}

async fn farewell(mut socket: Socket, reason: Option<Reason>) {
    let _ = timeout(GOODBYE, async {
        if let Some(reason) = reason {
            let _ = socket.send(Message::text(ToPhone::Denied { reason }.text())).await;
        }
        let _ = socket.close(None).await;
        while let Some(Ok(_)) = socket.next().await {}
    })
    .await;
}

async fn pair(
    core: &Arc<Core>,
    socket: &mut Socket,
    door: &Door,
    fingerprint: [u8; 32],
    device: String,
    name: &str,
    commit: &str,
) -> Result<String, Refusal> {
    let commit = wire::decode(commit).filter(|_| wire::device_ok(&device)).ok_or(Refusal::Denied(Reason::Bad))?;
    let slot = core.claim().map_err(Refusal::Denied)?;
    let nonce = identity::random::<32>().map_err(|_| Refusal::Gone)?;
    send(socket, Message::text(ToPhone::PairNonce { nonce: wire::encode(&nonce) }.text())).await?;
    let revealed = match timeout(core.tuning.handshake, next(socket)).await {
        Ok(Ok(FromPhone::PairReveal { nonce })) => wire::decode(&nonce).filter(|n| wire::sha256(&[n]) == commit),
        Ok(Err(Refusal::Gone)) => return Err(Refusal::Gone),
        Ok(_) => None,
        Err(_) => return Err(Refusal::Denied(Reason::Timeout)),
    };
    let Some(revealed) = revealed else {
        door.strike();
        return Err(Refusal::Denied(Reason::Bad));
    };
    let name = wire::tidy_name(name);
    let verdict = slot.show(&name, wire::pair_code(&fingerprint, &revealed, &nonce)).ok_or(Refusal::Denied(Reason::Closed))?;
    tracing::info!("a phone asks to be added");
    let verdict = tokio::select! {
        verdict = verdict => verdict.unwrap_or(Verdict::Closed),
        () = sleep(core.tuning.answer) => return Err(Refusal::Denied(Reason::Timeout)),
        () = hold(socket, core.tuning.ping) => return Err(Refusal::Gone),
    };
    match verdict {
        Verdict::Yes => {}
        Verdict::No => {
            door.strike();
            return Err(Refusal::Denied(Reason::Refused));
        }
        Verdict::Closed => return Err(Refusal::Denied(Reason::Closed)),
    }
    let token = core.approve(&device, &name).await.map_err(|e| {
        tracing::error!(error = %format!("{e:#}"), "the phone could not be saved");
        Refusal::Denied(Reason::Refused)
    })?;
    let id = core.state.lock().book.id.clone();
    let paired = ToPhone::Paired { token: wire::encode(&token), id: &id, name: &core.name }.text();
    if let Err(gone) = send(socket, Message::text(paired)).await {
        core.forget(&device);
        let _ = core.save_soon().await;
        core.announce();
        return Err(gone);
    }
    tracing::info!("a phone was added");
    Ok(device)
}

async fn hold(socket: &mut Socket, every: Duration) {
    let mut ping = ticker(every);
    loop {
        tokio::select! {
            frame = socket.next() => match frame {
                Some(Ok(Message::Ping(_) | Message::Pong(_))) => {}
                _ => return,
            },
            _ = ping.tick() => {
                if send(socket, Message::Ping(Bytes::new())).await.is_err() {
                    return;
                }
            }
        }
    }
}

fn ticker(every: Duration) -> tokio::time::Interval {
    let mut ticker = interval_at(Instant::now() + every, every);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
    ticker
}

struct Eyes {
    core: Arc<Core>,
    outbox: Arc<Outbox>,
    phone: String,
}

impl Viewer for Eyes {
    fn show(&self, shown: Shown) {
        match shown {
            Shown::Frame(frame) => self.outbox.frame(frame),
            Shown::On { width, height, monitor, monitors } => {
                self.outbox.drop_frames();
                self.outbox.reply(ToPhone::ScreenOn { width, height, monitor, monitors }.text());
            }
            Shown::Off(why) => {
                self.outbox.drop_frames();
                self.outbox.reply(ToPhone::ScreenOff { why }.text());
            }
        }
    }

    fn allowed(&self) -> bool {
        !self.outbox.is_over() && self.core.host.upgrade().is_some_and(|host| host.may_view())
    }

    fn watching(&self, on: bool) {
        if let Some(host) = self.core.host.upgrade() {
            host.viewed(&self.phone, on);
        }
    }
}

async fn session(core: Arc<Core>, socket: Socket, device: String) {
    let outbox = Arc::new(Outbox::new());
    let Some(seat) = core.join(&device, &outbox) else {
        return farewell(socket, Some(Reason::Unknown)).await;
    };
    save_quietly(&core).await;
    let (orders, queue) = mpsc::channel(MAX_QUEUED);
    tokio::spawn(carry_out(core.clone(), queue, outbox.clone()));
    let remote = Arc::new(Remote::new(Eyes { core: core.clone(), outbox: outbox.clone(), phone: core.name_of(&device) }));
    {
        let mut remotes = core.remotes.lock();
        remotes.retain(|r| r.strong_count() > 0);
        remotes.push(Arc::downgrade(&remote));
    }
    let (mut sink, mut stream) = socket.split();
    let end = tokio::select! {
        () = read(&core, &mut stream, orders, &outbox, &remote) => None,
        () = write(&core, &mut sink, &outbox) => None,
        end = outbox.ended() => Some(end),
    };
    drop(seat);
    remote.close();
    if let Ok(socket) = sink.reunite(stream) {
        farewell(socket, (end == Some(End::Removed)).then_some(Reason::Unknown)).await;
    }
    save_quietly(&core).await;
}

async fn save_quietly(core: &Arc<Core>) {
    if let Err(e) = core.save_soon().await {
        tracing::warn!(error = %format!("{e:#}"), "the list of phones could not be saved");
    }
}

async fn write(core: &Core, sink: &mut (impl SinkExt<Message, Error = Error> + Unpin), outbox: &Outbox) {
    let mut ping = ticker(core.tuning.ping);
    loop {
        let out = tokio::select! {
            out = outbox.next() => Some(out),
            _ = ping.tick() => None,
        };
        let message = match out {
            Some(Out::Text(text)) => Message::Text(text),
            Some(Out::Frame(frame)) => Message::Binary(frame),
            Some(Out::Welcome) => match core.welcome() {
                Some(text) => Message::text(text),
                None => return,
            },
            None => Message::Ping(Bytes::new()),
        };
        if !matches!(timeout(core.tuning.dead, sink.send(message)).await, Ok(Ok(()))) {
            return;
        }
    }
}

async fn read(
    core: &Core,
    stream: &mut (impl Stream<Item = Result<Message, Error>> + Unpin),
    orders: mpsc::Sender<Task>,
    outbox: &Outbox,
    remote: &Remote,
) {
    let room = Arc::new(Semaphore::new(MAX_ORDERS));
    while let Ok(Some(Ok(message))) = timeout(core.tuning.dead, stream.next()).await {
        let text = match message {
            Message::Text(text) => text,
            Message::Binary(_) | Message::Close(_) => return,
            _ => continue,
        };
        let Ok(message) = serde_json::from_str(&text) else {
            continue;
        };
        let message = match message {
            FromPhone::ScreenOpen { monitor } => {
                if let Err(e) = remote.open(monitor) {
                    tracing::warn!(error = %format!("{e:#}"), "the screen could not be shown");
                }
                continue;
            }
            FromPhone::ScreenClose => {
                remote.close();
                outbox.drop_frames();
                continue;
            }
            FromPhone::ScreenSeen { n } => {
                remote.seen(n);
                continue;
            }
            FromPhone::Hand(act) => {
                remote.hand(act);
                continue;
            }
            message => message,
        };
        let (order, action) = match read_order(message) {
            Ok(Some(order)) => order,
            Ok(None) => continue,
            Err((action, error)) => {
                outbox.reply(did(&action, &Did::failed(error)));
                continue;
            }
        };
        let urgent = matches!(order, Order::Stop | Order::Rest(_) | Order::Answer(_));
        let place = if urgent { None } else { room.clone().try_acquire_owned().ok() };
        if !urgent && place.is_none() {
            outbox.reply(did(action, &Did::failed(BUSY)));
            continue;
        }
        match orders.try_send(Task { order, action, _place: place }) {
            Ok(()) => {}
            Err(mpsc::error::TrySendError::Full(_)) => outbox.reply(did(action, &Did::failed(BUSY))),
            Err(mpsc::error::TrySendError::Closed(_)) => return,
        }
    }
}

struct Task {
    order: Order,
    action: &'static str,
    _place: Option<tokio::sync::OwnedSemaphorePermit>,
}

fn read_order(message: FromPhone) -> Result<Option<(Order, &'static str)>, (String, &'static str)> {
    Ok(match message {
        FromPhone::Say { text } if text.chars().count() > wire::MAX_SAY => {
            return Err(("say".into(), "That message is too long."));
        }
        FromPhone::Say { text } if text.trim().is_empty() => None,
        FromPhone::Say { text } => Some((Order::Say(text), "say")),
        FromPhone::Answer { yes } => Some((Order::Answer(yes), "answer")),
        FromPhone::Stop => Some((Order::Stop, "stop")),
        FromPhone::Rest { ms } => Some((Order::Rest(Duration::from_millis(ms.min(wire::MAX_REST))), "rest")),
        FromPhone::OpenFile { path } if path.trim().is_empty() || path.len() > wire::MAX_PATH => {
            return Err(("open_file".into(), "That is not a file."));
        }
        FromPhone::OpenFile { path } => Some((Order::OpenFile(path), "open_file")),
        FromPhone::Do { action } => match Quick::parse(&action) {
            Some(quick) => Some((Order::Do(quick), quick.name())),
            None => return Err((action.chars().take(40).collect(), "This version of Nova does not know that button.")),
        },
        _ => None,
    })
}

fn did(action: &str, did: &Did) -> String {
    ToPhone::Did { action, value: did.value, error: did.error.as_deref() }.text()
}

async fn carry_out(core: Arc<Core>, mut queue: mpsc::Receiver<Task>, outbox: Arc<Outbox>) {
    while let Some(Task { order, action, _place }) = queue.recv().await {
        let Some(host) = core.host.upgrade() else {
            return;
        };
        if outbox.is_removed() || !core.state.lock().enabled {
            return;
        }
        let outbox = outbox.clone();
        let mut work = Box::pin(async move {
            let _place = _place;
            let always = matches!(order, Order::Do(_) | Order::OpenFile(_));
            let result = host.order(order).await;
            if always || result.error.is_some() {
                outbox.reply(did(action, &result));
            }
        });
        if (&mut work).now_or_never().is_none() {
            tokio::spawn(work);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orders_are_checked_before_they_reach_nova() {
        let read = |json: &str| read_order(serde_json::from_str(json).unwrap()).map(|o| o.map(|(order, _)| order));
        assert!(read(r#"{"t":"say","text":"hi","later":1}"#) == Ok(Some(Order::Say("hi".into()))));
        assert!(read(r#"{"t":"say","text":"  "}"#) == Ok(None));
        assert!(read(r#"{"t":"new_thing","x":1}"#) == Ok(None));
        assert!(read(r#"{"t":"hello"}"#) == Ok(None));
        assert!(read(r#"{"t":"rest","ms":1500}"#) == Ok(Some(Order::Rest(Duration::from_millis(1500)))));
        assert!(read(r#"{"t":"rest","ms":99999999}"#) == Ok(Some(Order::Rest(Duration::from_secs(60)))));
        assert!(read(r#"{"t":"do","action":"format_disk"}"#).is_err());
        assert!(read(&format!(r#"{{"t":"say","text":"{}"}}"#, "é".repeat(8000))).is_ok());
        assert!(read(&format!(r#"{{"t":"say","text":"{}"}}"#, "e".repeat(8001))).is_err());
        for quick in Quick::ALL {
            assert!(read(&format!(r#"{{"t":"do","action":"{}"}}"#, quick.name())) == Ok(Some(Order::Do(quick))));
        }
    }
}

// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Pruebas de punta a punta contra un celular falso que sigue `PROTOCOL.md`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tokio::time::timeout;
use tokio_rustls::TlsAcceptor;

use super::connection::Connection;
use super::session::{self, Control, SessionEnd, SessionEvent};
use super::*;
use crate::identity::Identity;
use crate::pairing;
use crate::protocol::frame::{read_frame, write_frame};
use crate::protocol::message::{
    Envelope, Keys, Message, NotifItem, NotifPosted, PresenceInfo, Proof, Reply, ResultBody,
    SendMessage,
};
use crate::protocol::{PROTOCOL_VERSION, reason};
use crate::transport::tests::{allow, phone_acceptor};

const KEY_B64: &str = "AwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwMDAwM=";

/// Qué hace el celular falso con cada conexión.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Script {
    /// Sesión normal: bienvenida, batería y pongs hasta que la PC cierre o desvincule.
    Session,
    /// Emparejamiento con este secreto y luego sesión normal.
    Pair([u8; 16]),
    /// Bienvenida, batería y corta la conexión de golpe.
    DropAfterWelcome,
    /// Exige QR para esta PC.
    ScanRequired,
}

struct FakePhone {
    identity: Identity,
    addr: std::net::SocketAddr,
    /// Lo que la PC mandó, en orden de llegada (tipos).
    seen: Arc<Mutex<Vec<String>>>,
}

impl FakePhone {
    async fn start(pc: Fingerprint, scripts: Vec<Script>) -> Self {
        let identity = Identity::generate().expect("cel");
        let acceptor = phone_acceptor(&identity, allow(vec![pc]));
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let phone_fp = identity.fingerprint;
        let log = seen.clone();
        tokio::spawn(async move {
            let mut scripts = scripts.into_iter();
            while let Ok((tcp, _)) = listener.accept().await {
                let script = scripts.next().unwrap_or(Script::Session);
                let acceptor: TlsAcceptor = acceptor.clone();
                let log = log.clone();
                tokio::spawn(async move {
                    if let Ok(tls) = acceptor.accept(tcp).await {
                        serve(tls, script, pc, phone_fp, log).await;
                    }
                });
            }
        });
        Self {
            identity,
            addr,
            seen,
        }
    }

    fn seen(&self) -> Vec<String> {
        self.seen.lock().expect("log").clone()
    }
}

async fn serve<S>(
    mut tls: S,
    script: Script,
    pc: Fingerprint,
    phone: Fingerprint,
    log: Arc<Mutex<Vec<String>>>,
) where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    let mut next_id = 0u64;
    let mut send = |message: Message, re: Option<u64>| {
        next_id += 1;
        message.envelope(next_id, re)
    };
    let recv = async |tls: &mut S| -> Option<Envelope> {
        let envelope = read_frame(tls).await.ok()??;
        log.lock().expect("log").push(envelope.kind.clone());
        Some(envelope)
    };
    let Some(hello) = recv(&mut tls).await else {
        return;
    };
    assert_eq!(hello.kind, "sys.hello");
    if script == Script::ScanRequired {
        let bye = send(Message::bye(reason::SCAN_REQUIRED), None);
        let _ = write_frame(&mut tls, &bye).await;
        return;
    }
    let welcome = |paired: bool| {
        Message::Welcome(Welcome {
            protocol: PROTOCOL_VERSION,
            name: "Pixel de prueba".into(),
            os: "android".into(),
            app_version: "0.0.3".into(),
            paired,
            auto_reconnect: true,
            presence_key: paired.then(|| KEY_B64.to_owned()),
            presence: PresenceInfo { ble: false },
            topics: vec!["battery".into()],
        })
    };
    if let Script::Pair(secret) = script {
        let first = send(welcome(false), None);
        let _ = write_frame(&mut tls, &first).await;
        let Some(request) = recv(&mut tls).await else {
            return;
        };
        let Ok(Message::PairRequest(Proof { proof })) = Message::parse(&request) else {
            return;
        };
        assert_eq!(proof, pairing::pc_proof(&secret, pc, phone));
        let accept = send(
            Message::PairAccept(Proof {
                proof: pairing::phone_proof(&secret, phone, pc),
            }),
            Some(request.id),
        );
        let _ = write_frame(&mut tls, &accept).await;
    }
    let second = send(welcome(true), None);
    let _ = write_frame(&mut tls, &second).await;
    let battery = send(
        Message::BatteryState(BatteryState {
            percent: 81,
            charging: true,
        }),
        None,
    );
    let _ = write_frame(&mut tls, &battery).await;
    if script == Script::DropAfterWelcome {
        return;
    }
    while let Some(envelope) = recv(&mut tls).await {
        match envelope.kind.as_str() {
            "sys.ping" => {
                let pong = send(Message::Pong, Some(envelope.id));
                if write_frame(&mut tls, &pong).await.is_err() {
                    return;
                }
            }
            "sys.bye" => return,
            // Órdenes: una se cumple, otra se rechaza y la última corta la sesión a medias.
            "notif.reply" => {
                let done = send(Message::Result(ok_result(None)), Some(envelope.id));
                let _ = write_frame(&mut tls, &done).await;
            }
            "contacts.list" => {
                let refused = send(
                    Message::Result(ok_result(Some("no_access"))),
                    Some(envelope.id),
                );
                let _ = write_frame(&mut tls, &refused).await;
            }
            "msg.send" => {
                let posted = send(
                    Message::NotifPosted(Box::new(NotifPosted {
                        item: NotifItem {
                            key: "k".into(),
                            app: "com.whatsapp".into(),
                            title: "Ana".into(),
                            text: "Hola".into(),
                            age_ms: 0,
                            conversation: true,
                            can_reply: true,
                            avatar: None,
                            media: None,
                            messages: Vec::new(),
                        },
                        alert: true,
                    })),
                    None,
                );
                let _ = write_frame(&mut tls, &posted).await;
                return;
            }
            _ => {}
        }
    }
}

fn ok_result(error: Option<&str>) -> ResultBody {
    ResultBody {
        ok: error.is_none(),
        error: error.map(str::to_owned),
        message: None,
    }
}

async fn connect(pc: &Arc<Identity>, phone: &FakePhone, pinned: bool) -> Connection {
    let transport = Transport::new(pc.clone());
    let expected = pinned.then_some(phone.identity.fingerprint);
    let (stream, seen) = transport
        .connect(phone.addr, expected, Duration::from_secs(2))
        .await
        .expect("conectar");
    assert_eq!(seen, phone.identity.fingerprint);
    Connection::new(stream)
}

#[tokio::test]
async fn pairing_binds_both_fingerprints_and_session_flows() {
    let pc = Arc::new(Identity::generate().expect("pc"));
    let secret = [5u8; 16];
    let phone = FakePhone::start(pc.fingerprint, vec![Script::Pair(secret)]).await;
    let mut conn = connect(&pc, &phone, false).await;

    let first = session::greet(&mut conn, &session::our_hello())
        .await
        .expect("saludo");
    assert!(!first.paired);
    let welcome = session::pair(
        &mut conn,
        &secret,
        pc.fingerprint,
        phone.identity.fingerprint,
    )
    .await
    .expect("emparejar");
    assert!(welcome.paired);
    assert_eq!(welcome.presence_key.as_deref(), Some(KEY_B64));

    let (control_tx, mut control_rx) = mpsc::channel(1);
    let (events_tx, mut events) = mpsc::unbounded_channel();
    let running = tokio::spawn(async move {
        session::run(conn, &mut control_rx, None, move |event| {
            let _ = events_tx.send(event);
        })
        .await
    });
    let event = timeout(Duration::from_secs(2), events.recv())
        .await
        .expect("evento")
        .expect("batería");
    assert_eq!(
        event,
        SessionEvent::Battery(BatteryState {
            percent: 81,
            charging: true
        })
    );
    control_tx.send(Control::Revoke).await.expect("orden");
    let end = timeout(Duration::from_secs(2), running)
        .await
        .expect("terminar")
        .expect("tarea");
    assert_eq!(end, SessionEnd::LocalRevoke);
    tokio::time::sleep(Duration::from_millis(100)).await;
    let seen = phone.seen();
    assert!(
        seen.ends_with(&["pair.revoke".to_owned(), "sys.bye".to_owned()]),
        "{seen:?}"
    );
}

#[tokio::test]
async fn orders_get_their_answer_or_fail_when_the_session_ends() {
    let pc = Arc::new(Identity::generate().expect("pc"));
    let secret = [2u8; 16];
    let phone = FakePhone::start(pc.fingerprint, vec![Script::Pair(secret)]).await;
    let mut conn = connect(&pc, &phone, false).await;
    session::greet(&mut conn, &session::our_hello())
        .await
        .expect("saludo");
    session::pair(
        &mut conn,
        &secret,
        pc.fingerprint,
        phone.identity.fingerprint,
    )
    .await
    .expect("emparejar");

    let (control_tx, mut control_rx) = mpsc::channel(4);
    let (events_tx, mut events) = mpsc::unbounded_channel();
    let running = tokio::spawn(async move {
        session::run(conn, &mut control_rx, None, move |event| {
            let _ = events_tx.send(event);
        })
        .await
    });
    let ask = |message: Message| {
        let (reply, answer) = tokio::sync::oneshot::channel();
        control_tx
            .try_send(Control::Order(session::Order { message, reply }))
            .expect("orden");
        answer
    };

    let answer = ask(Message::NotifReply(Reply {
        key: "k".into(),
        text: "Voy".into(),
    }));
    let body = timeout(Duration::from_secs(2), answer)
        .await
        .expect("a tiempo")
        .expect("respuesta")
        .expect("cumplida");
    assert_eq!(body["ok"], true);

    let answer = ask(Message::ContactsList);
    let refused = timeout(Duration::from_secs(2), answer)
        .await
        .expect("a tiempo")
        .expect("respuesta");
    assert_eq!(refused, Err(OrderError::Refused("no_access".into())));

    // El celular avisa de una notificación nueva y corta: la orden en vuelo no queda colgada.
    let answer = ask(Message::MsgSend(SendMessage {
        channel: "sms".into(),
        to: "+52".into(),
        text: "Hola".into(),
        name: None,
    }));
    let orphan = timeout(Duration::from_secs(2), answer)
        .await
        .expect("a tiempo");
    assert!(
        orphan.is_err(),
        "sin sesión, la orden se suelta: {orphan:?}"
    );
    let end = timeout(Duration::from_secs(2), running)
        .await
        .expect("terminar")
        .expect("tarea");
    assert_eq!(end, SessionEnd::Closed);

    let mut posted = None;
    while let Ok(event) = events.try_recv() {
        if let SessionEvent::Notifications(NotifUpdate::Posted { item, alert }) = event {
            posted = Some((item.title.clone(), alert));
        }
    }
    assert_eq!(posted, Some(("Ana".to_owned(), true)));
    // Descartar no necesita respuesta para seguir: solo comprobar que el tipo existe.
    assert_eq!(
        Message::NotifDismiss(Keys { keys: vec![] }).kind(),
        "notif.dismiss"
    );
}

#[tokio::test]
async fn wrong_secret_is_caught_by_the_phone_proof() {
    let pc = Arc::new(Identity::generate().expect("pc"));
    // El celular escaneó otro código: sus pruebas no cuadran con nuestro secreto.
    let phone = FakePhone::start(pc.fingerprint, vec![Script::Pair([1u8; 16])]).await;
    let mut conn = connect(&pc, &phone, false).await;
    session::greet(&mut conn, &session::our_hello())
        .await
        .expect("saludo");
    // El celular falso afirma (assert) sobre nuestra prueba y corta: nosotros vemos el cierre.
    let result = session::pair(
        &mut conn,
        &[2u8; 16],
        pc.fingerprint,
        phone.identity.fingerprint,
    )
    .await;
    assert!(result.is_err());
}

/// Arranca el enlace completo con este celular ya vinculado en disco.
fn start_link(pc_dir: &std::path::Path, phone: &FakePhone) -> mpsc::UnboundedReceiver<Event> {
    start_link_with(pc_dir, phone, true)
}

fn start_link_with(
    pc_dir: &std::path::Path,
    phone: &FakePhone,
    auto_reconnect: bool,
) -> mpsc::UnboundedReceiver<Event> {
    let mut stored = PairedPhone::new(phone.identity.fingerprint, "Pixel".into());
    stored.auto_reconnect = auto_reconnect;
    stored.last_endpoint = Some(phone.addr);
    stored.settings.subnet_sweep = false;
    let phones = Phones {
        phones: vec![stored],
        active: None,
    };
    store::save_phones(pc_dir, &phones).expect("guardar");
    let (tx, rx) = mpsc::unbounded_channel();
    let handle = start_in(pc_dir.to_path_buf(), move |event| {
        let _ = tx.send(event);
    })
    .expect("arrancar");
    // Mantener vivo el canal de órdenes mientras dure la prueba.
    std::mem::forget(handle);
    rx
}

async fn wait_for(
    events: &mut mpsc::UnboundedReceiver<Event>,
    limit: Duration,
    mut want: impl FnMut(&PhoneView) -> bool,
) -> PhoneView {
    timeout(limit, async {
        loop {
            if let Some(Event::Phones { phones, .. }) = events.recv().await {
                if let Some(view) = phones.into_iter().find(|p| want(p)) {
                    return view;
                }
            }
        }
    })
    .await
    .expect("el estado esperado no llegó a tiempo")
}

#[tokio::test]
async fn supervisor_reconnects_after_a_drop_and_keeps_battery_in_sync() {
    if discovery::local_networks().is_empty() {
        // Sin red local el supervisor espera, como debe; no hay nada que probar aquí.
        return;
    }
    let dir = store::tests::temp_dir("reconnect");
    let pc = Identity::load_or_create(&dir).expect("pc");
    let phone = FakePhone::start(
        pc.fingerprint,
        vec![Script::DropAfterWelcome, Script::Session],
    )
    .await;
    let mut events = start_link(&dir, &phone);

    let first = wait_for(&mut events, Duration::from_secs(5), |p| p.battery.is_some()).await;
    assert_eq!(first.battery.map(|b| b.percent), Some(81));
    // El celular cortó: la batería se borra de memoria y el supervisor vuelve a conectar.
    wait_for(&mut events, Duration::from_secs(5), |p| p.battery.is_none()).await;
    let again = wait_for(&mut events, Duration::from_secs(8), |p| {
        p.status == PhoneStatus::Connected && p.battery.is_some()
    })
    .await;
    assert_eq!(again.name, "Pixel de prueba");
    let saved = store::load_phones(&dir).expect("cargar");
    assert_eq!(saved.phones[0].presence_key.as_deref(), Some(KEY_B64));
}

#[tokio::test]
async fn scan_required_halts_until_told_otherwise() {
    if discovery::local_networks().is_empty() {
        return;
    }
    let dir = store::tests::temp_dir("scan");
    let pc = Identity::load_or_create(&dir).expect("pc");
    let phone = FakePhone::start(pc.fingerprint, vec![Script::ScanRequired]).await;
    let mut events = start_link(&dir, &phone);
    wait_for(&mut events, Duration::from_secs(5), |p| {
        p.status == PhoneStatus::ScanRequired
    })
    .await;
    // No insiste: una sola conexión.
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(phone.seen(), vec!["sys.hello".to_owned()]);
}

#[tokio::test]
async fn a_phone_that_asks_for_the_code_is_not_searched() {
    let dir = store::tests::temp_dir("asks-code");
    let pc = Identity::load_or_create(&dir).expect("pc");
    let phone = FakePhone::start(pc.fingerprint, vec![]).await;
    let mut events = start_link_with(&dir, &phone, false);
    wait_for(&mut events, Duration::from_secs(5), |p| {
        p.status == PhoneStatus::ScanRequired
    })
    .await;
    // Ni un solo intento: el celular tiene el puerto cerrado para esta PC.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(phone.seen().is_empty());
}

#[tokio::test]
async fn unknown_pc_is_rejected_and_stops_retrying() {
    if discovery::local_networks().is_empty() {
        return;
    }
    let dir = store::tests::temp_dir("rejected");
    let _pc = Identity::load_or_create(&dir).expect("pc");
    // El celular solo conoce otra PC.
    let phone = FakePhone::start(Fingerprint::of_cert(b"otra"), vec![]).await;
    let mut events = start_link(&dir, &phone);
    wait_for(&mut events, Duration::from_secs(5), |p| {
        p.status == PhoneStatus::Rejected
    })
    .await;
}

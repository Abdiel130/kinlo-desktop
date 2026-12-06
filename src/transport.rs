// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Abdiel Chávez
//! Transporte: cliente TCP + TLS 1.3 mutuo con la huella del celular fijada.
//!
//! La PC solo hace conexiones salientes. Cada error de red se clasifica para que la UI pueda
//! decir qué pasa (el celular no escucha, un firewall bloquea, el celular ya no nos reconoce…).

use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::{
    ClientSessionStore, Resumption, Tls12ClientSessionValue, Tls13ClientSessionValue,
};
use rustls::crypto::{CryptoProvider, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{
    AlertDescription, CertificateError, ClientConfig, DigitallySignedStruct, NamedGroup,
    SignatureScheme,
};
use tokio::io::AsyncReadExt;
use tokio::net::{TcpSocket, TcpStream};
use tokio::sync::Notify;
use tokio::time::timeout;
use tokio_rustls::TlsConnector;
use tokio_rustls::client::TlsStream;

use crate::identity::{Fingerprint, Identity};

pub type Stream = TlsStream<TcpStream>;

/// Cuánto se espera, tras el saludo TLS, a que el celular diga si aceptó el certificado de esta
/// PC. Un celular que acepta responde en un ida y vuelta; si no manda tickets de sesión, se sigue
/// al agotarse esta espera, como si hubiera aceptado.
const ACCEPT_WAIT: Duration = Duration::from_millis(500);

/// Por qué no se pudo abrir (o se cayó) una conexión.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ConnectError {
    /// El equipo existe pero nadie escucha en ese puerto: Kinlo no está abierto en el celular,
    /// o el celular cerró su servidor porque la red no está permitida.
    #[error("conexión rechazada")]
    Refused,
    /// Nadie respondió a tiempo: otro equipo, otra red, aislamiento de clientes o un firewall
    /// que descarta paquetes en silencio.
    #[error("tiempo de espera agotado")]
    TimedOut,
    /// No hay ruta a ese equipo desde aquí.
    #[error("equipo inalcanzable")]
    Unreachable,
    /// Esta PC no deja salir la conexión (firewall o antivirus local).
    #[error("bloqueado por un firewall de esta PC")]
    Blocked,
    /// Respondió un equipo con otra huella: no es nuestro celular.
    #[error("el equipo no es el celular vinculado")]
    WrongPeer,
    /// El celular rechazó nuestro certificado: ya no reconoce esta PC.
    #[error("el celular rechazó esta PC")]
    Rejected,
    #[error("error de TLS: {0}")]
    Tls(String),
    #[error("error de red: {0}")]
    Io(String),
}

impl ConnectError {
    /// Clasifica un error de E/S, incluidos los de TLS que vienen envueltos.
    pub fn from_io(error: &io::Error) -> Self {
        if let Some(tls) = error
            .get_ref()
            .and_then(|e| e.downcast_ref::<rustls::Error>())
        {
            return Self::from_tls(tls);
        }
        match error.kind() {
            io::ErrorKind::ConnectionRefused => Self::Refused,
            io::ErrorKind::TimedOut => Self::TimedOut,
            io::ErrorKind::HostUnreachable | io::ErrorKind::NetworkUnreachable => Self::Unreachable,
            io::ErrorKind::PermissionDenied => Self::Blocked,
            _ => Self::Io(error.to_string()),
        }
    }

    pub fn from_tls(error: &rustls::Error) -> Self {
        match error {
            rustls::Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure) => {
                Self::WrongPeer
            }
            rustls::Error::AlertReceived(alert) if is_rejection(*alert) => Self::Rejected,
            other => Self::Tls(other.to_string()),
        }
    }
}

/// Alertas con las que un servidor TLS rechaza el certificado del cliente.
fn is_rejection(alert: AlertDescription) -> bool {
    matches!(
        alert,
        AlertDescription::BadCertificate
            | AlertDescription::CertificateUnknown
            | AlertDescription::UnknownCA
            | AlertDescription::AccessDenied
            | AlertDescription::CertificateRequired
            | AlertDescription::HandshakeFailure
    )
}

/// Cliente TLS de esta PC.
#[derive(Clone)]
pub struct Transport {
    identity: Arc<Identity>,
    provider: Arc<CryptoProvider>,
}

impl Transport {
    pub fn new(identity: Arc<Identity>) -> Self {
        Self {
            identity,
            provider: Arc::new(rustls::crypto::ring::default_provider()),
        }
    }

    pub fn identity(&self) -> &Identity {
        &self.identity
    }

    /// Conecta y completa el saludo TLS. Con `expected = None` (emparejamiento) acepta cualquier
    /// huella y la devuelve para que el emparejamiento la ate a las pruebas.
    pub async fn connect(
        &self,
        addr: SocketAddr,
        expected: Option<Fingerprint>,
        limit: Duration,
    ) -> Result<(Stream, Fingerprint), ConnectError> {
        let tcp = match timeout(limit, open_tcp(addr)).await {
            Ok(Ok(tcp)) => tcp,
            Ok(Err(error)) => return Err(ConnectError::from_io(&error)),
            Err(_) => return Err(ConnectError::TimedOut),
        };
        // Mensajes pequeños: que salgan de inmediato.
        tcp.set_nodelay(true)
            .map_err(|e| ConnectError::from_io(&e))?;
        let verdict = Arc::new(Verdict::default());
        let config = self
            .client_config(expected, verdict.clone())
            .map_err(|e| ConnectError::Tls(e.to_string()))?;
        let connector = TlsConnector::from(Arc::new(config));
        let name = ServerName::IpAddress(addr.ip().into());
        let mut stream = match timeout(limit, connector.connect(name, tcp)).await {
            Ok(Ok(stream)) => stream,
            Ok(Err(error)) => return Err(ConnectError::from_io(&error)),
            Err(_) => return Err(ConnectError::TimedOut),
        };
        if let Ok(Err(error)) = timeout(ACCEPT_WAIT.min(limit), verdict.wait(&mut stream)).await {
            return Err(error);
        }
        let peer = stream
            .get_ref()
            .1
            .peer_certificates()
            .and_then(|certs| certs.first())
            .map(|cert| Fingerprint::of_cert(cert.as_ref()))
            .ok_or_else(|| ConnectError::Tls("el celular no presentó certificado".into()))?;
        Ok((stream, peer))
    }

    fn client_config(
        &self,
        expected: Option<Fingerprint>,
        verdict: Arc<Verdict>,
    ) -> Result<ClientConfig, rustls::Error> {
        let verifier = PinnedVerifier {
            expected,
            provider: self.provider.clone(),
        };
        let cert = CertificateDer::from(self.identity.cert_der.clone());
        let key = PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(self.identity.key_der.clone()));
        let mut config = ClientConfig::builder_with_provider(self.provider.clone())
            .with_protocol_versions(&[&rustls::version::TLS13])?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(verifier))
            .with_client_auth_cert(vec![cert], key)?;
        // Sin SNI: nos conectamos por IP y el celular no lo necesita.
        config.enable_sni = false;
        // Sin reanudar sesiones (cada conexión presenta el certificado completo); los tickets
        // solo sirven para saber que el celular aceptó a esta PC.
        config.resumption = Resumption::store(verdict);
        Ok(config)
    }
}

/// Lo que el celular respondió al certificado de esta PC.
///
/// En TLS 1.3 la PC termina su parte del saludo antes de que el celular revise su certificado.
/// Si la PC mandara `sys.hello` de inmediato y el celular la rechazara, el celular cerraría con
/// ese mensaje sin leer y su sistema mandaría un RST. Windows descarta lo que aún no se leyó al
/// recibir un RST, así que la alerta de rechazo se perdería y el celular se vería como un corte
/// de red. Por eso la PC calla hasta saber la respuesta: un ticket de sesión significa
/// «aceptada» y la alerta llega completa en cualquier sistema.
#[derive(Debug, Default)]
struct Verdict {
    accepted: AtomicBool,
    notify: Notify,
}

impl Verdict {
    /// Espera el ticket del celular o lo que llegue en su lugar (la alerta de rechazo, un cierre).
    async fn wait(&self, stream: &mut Stream) -> Result<(), ConnectError> {
        let mut byte = [0u8; 1];
        let read = tokio::select! {
            biased;
            () = self.notify.notified() => return Ok(()),
            read = stream.read(&mut byte) => read,
        };
        // El ticket pudo llegar en la misma lectura que un cierre: lo que cuenta es que aceptó, y
        // el cierre lo verá la sesión.
        if self.accepted.load(Ordering::Acquire) {
            return Ok(());
        }
        match read {
            Err(error) => Err(ConnectError::from_io(&error)),
            Ok(0) => Err(ConnectError::Io("el celular cerró la conexión".into())),
            Ok(_) => Err(ConnectError::Tls(
                "el celular habló antes del saludo".into(),
            )),
        }
    }
}

impl ClientSessionStore for Verdict {
    fn set_kx_hint(&self, _: ServerName<'static>, _: NamedGroup) {}

    fn kx_hint(&self, _: &ServerName<'_>) -> Option<NamedGroup> {
        None
    }

    fn set_tls12_session(&self, _: ServerName<'static>, _: Tls12ClientSessionValue) {}

    fn tls12_session(&self, _: &ServerName<'_>) -> Option<Tls12ClientSessionValue> {
        None
    }

    fn remove_tls12_session(&self, _: &ServerName<'static>) {}

    fn insert_tls13_ticket(&self, _: ServerName<'static>, _: Tls13ClientSessionValue) {
        self.accepted.store(true, Ordering::Release);
        self.notify.notify_one();
    }

    fn take_tls13_ticket(&self, _: &ServerName<'static>) -> Option<Tls13ClientSessionValue> {
        None
    }
}

/// Abre la conexión TCP. Por separado del saludo TLS porque en Windows hay que ajustar el socket
/// antes de conectar.
async fn open_tcp(addr: SocketAddr) -> io::Result<TcpStream> {
    let socket = if addr.is_ipv4() {
        TcpSocket::new_v4()?
    } else {
        TcpSocket::new_v6()?
    };
    #[cfg(windows)]
    fail_fast_on_refused(&socket);
    socket.connect(addr).await
}

/// Windows reintenta el SYN durante unos 2 s aunque el celular conteste con un rechazo, así que
/// la espera se agota antes y un celular con Kinlo cerrado se leería como «no encontrado». Sin
/// reintentos de SYN, el rechazo llega al instante. En una red local la espera completa es más
/// corta que el primer reintento, así que no se pierde nada.
#[cfg(windows)]
fn fail_fast_on_refused(socket: &TcpSocket) {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{
        SIO_TCP_INITIAL_RTO, SOCKET, SOCKET_ERROR, TCP_INITIAL_RTO_PARAMETERS, WSAGetLastError,
        WSAIoctl,
    };
    // En los encabezados de Windows son `(USHORT) -1` y `(UCHAR) -2`.
    const UNSPECIFIED_RTT: u16 = u16::MAX;
    const NO_SYN_RETRANSMISSIONS: u8 = u8::MAX - 1;
    let params = TCP_INITIAL_RTO_PARAMETERS {
        Rtt: UNSPECIFIED_RTT,
        MaxSynRetransmissions: NO_SYN_RETRANSMISSIONS,
    };
    let mut returned = 0u32;
    // SAFETY: el socket está abierto mientras dure la llamada, el búfer de entrada apunta a una
    // estructura viva con su tamaño real, no hay búfer de salida y la llamada es síncrona.
    let result = unsafe {
        WSAIoctl(
            socket.as_raw_socket() as SOCKET,
            SIO_TCP_INITIAL_RTO,
            (&raw const params).cast(),
            size_of::<TCP_INITIAL_RTO_PARAMETERS>() as u32,
            std::ptr::null_mut(),
            0,
            &mut returned,
            std::ptr::null_mut(),
            None,
        )
    };
    if result == SOCKET_ERROR {
        // Sin el ajuste todo sigue funcionando; solo el rechazo tarda más en notarse.
        // SAFETY: solo lee el último error del hilo actual.
        let code = unsafe { WSAGetLastError() };
        log::warn!("no se pudo acortar el rechazo de conexión: código {code}");
    }
}

/// Verifica el certificado del celular por su huella, no por una autoridad.
#[derive(Debug)]
struct PinnedVerifier {
    expected: Option<Fingerprint>,
    provider: Arc<CryptoProvider>,
}

impl ServerCertVerifier for PinnedVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        match self.expected {
            Some(expected) if Fingerprint::of_cert(end_entity.as_ref()) != expected => Err(
                rustls::Error::InvalidCertificate(CertificateError::ApplicationVerificationFailure),
            ),
            _ => Ok(ServerCertVerified::assertion()),
        }
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        // Solo se negocia TLS 1.3.
        Err(rustls::Error::PeerIncompatible(
            rustls::PeerIncompatible::Tls12NotOffered,
        ))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        // La firma sí se verifica: prueba que el celular tiene la llave de ese certificado.
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.provider.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.provider
            .signature_verification_algorithms
            .supported_schemes()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use rustls::ServerConfig;
    use rustls::server::danger::{ClientCertVerified, ClientCertVerifier};
    use rustls::{DistinguishedName, client::danger::HandshakeSignatureValid as Valid};
    use tokio::net::TcpListener;
    use tokio_rustls::TlsAcceptor;

    /// Verificador de cliente para el celular de prueba: acepta solo las huellas dadas.
    #[derive(Debug)]
    pub struct AllowList {
        pub allowed: std::sync::Mutex<Vec<Fingerprint>>,
        pub provider: Arc<CryptoProvider>,
    }

    impl ClientCertVerifier for AllowList {
        fn root_hint_subjects(&self) -> &[DistinguishedName] {
            &[]
        }

        fn verify_client_cert(
            &self,
            end_entity: &CertificateDer<'_>,
            _intermediates: &[CertificateDer<'_>],
            _now: UnixTime,
        ) -> Result<ClientCertVerified, rustls::Error> {
            let fp = Fingerprint::of_cert(end_entity.as_ref());
            let allowed = self
                .allowed
                .lock()
                .map(|a| a.contains(&fp))
                .unwrap_or(false);
            if allowed {
                Ok(ClientCertVerified::assertion())
            } else {
                Err(rustls::Error::InvalidCertificate(
                    CertificateError::UnknownIssuer,
                ))
            }
        }

        fn verify_tls12_signature(
            &self,
            _message: &[u8],
            _cert: &CertificateDer<'_>,
            _dss: &DigitallySignedStruct,
        ) -> Result<Valid, rustls::Error> {
            Err(rustls::Error::General("solo TLS 1.3".into()))
        }

        fn verify_tls13_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<Valid, rustls::Error> {
            verify_tls13_signature(
                message,
                cert,
                dss,
                &self.provider.signature_verification_algorithms,
            )
        }

        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            self.provider
                .signature_verification_algorithms
                .supported_schemes()
        }
    }

    /// Servidor TLS que hace de celular en las pruebas.
    pub fn phone_acceptor(phone: &Identity, allowed: Arc<AllowList>) -> TlsAcceptor {
        let provider = allowed.provider.clone();
        let config = ServerConfig::builder_with_provider(provider)
            .with_protocol_versions(&[&rustls::version::TLS13])
            .expect("tls13")
            .with_client_cert_verifier(allowed)
            .with_single_cert(
                vec![CertificateDer::from(phone.cert_der.clone())],
                PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(phone.key_der.clone())),
            )
            .expect("config");
        TlsAcceptor::from(Arc::new(config))
    }

    pub fn allow(fps: Vec<Fingerprint>) -> Arc<AllowList> {
        Arc::new(AllowList {
            allowed: std::sync::Mutex::new(fps),
            provider: Arc::new(rustls::crypto::ring::default_provider()),
        })
    }

    #[tokio::test]
    async fn pinned_connect_succeeds_and_wrong_pin_fails() {
        let pc = Arc::new(Identity::generate().expect("pc"));
        let phone = Identity::generate().expect("cel");
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        let acceptor = phone_acceptor(&phone, allow(vec![pc.fingerprint]));
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                let acceptor = acceptor.clone();
                tokio::spawn(async move {
                    let _ = acceptor.accept(tcp).await;
                });
            }
        });
        let transport = Transport::new(pc);
        let (_, seen) = transport
            .connect(addr, Some(phone.fingerprint), Duration::from_secs(2))
            .await
            .expect("conectar");
        assert_eq!(seen, phone.fingerprint);
        let other = Fingerprint::of_cert(b"otro");
        let error = transport
            .connect(addr, Some(other), Duration::from_secs(2))
            .await
            .err();
        assert_eq!(error, Some(ConnectError::WrongPeer));
    }

    /// Celular de prueba que acepta o rechaza y luego se queda esperando el `sys.hello`.
    async fn phone_server(phone: &Identity, allowed: Arc<AllowList>, tickets: usize) -> SocketAddr {
        let mut config = ServerConfig::clone(phone_acceptor(phone, allowed).config());
        config.send_tls13_tickets = tickets;
        let acceptor = TlsAcceptor::from(Arc::new(config));
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");
        tokio::spawn(async move {
            while let Ok((tcp, _)) = listener.accept().await {
                let acceptor = acceptor.clone();
                tokio::spawn(async move {
                    if let Ok(mut tls) = acceptor.accept(tcp).await {
                        let mut buf = [0u8; 64];
                        let _ = tls.read(&mut buf).await;
                    }
                });
            }
        });
        addr
    }

    /// El rechazo se sabe al conectar, antes de que la PC escriba nada: así el celular no cierra
    /// con datos sin leer y la alerta no se pierde en Windows.
    #[tokio::test]
    async fn rejection_is_known_before_the_pc_speaks() {
        let pc = Arc::new(Identity::generate().expect("pc"));
        let phone = Identity::generate().expect("cel");
        let addr = phone_server(&phone, allow(vec![]), 2).await;
        let error = Transport::new(pc)
            .connect(addr, Some(phone.fingerprint), Duration::from_secs(2))
            .await
            .err();
        assert_eq!(error, Some(ConnectError::Rejected));
    }

    #[tokio::test]
    async fn acceptance_is_confirmed_by_the_ticket_without_waiting() {
        let pc = Arc::new(Identity::generate().expect("pc"));
        let phone = Identity::generate().expect("cel");
        let addr = phone_server(&phone, allow(vec![pc.fingerprint]), 2).await;
        let start = std::time::Instant::now();
        Transport::new(pc)
            .connect(addr, Some(phone.fingerprint), Duration::from_secs(2))
            .await
            .expect("conectar");
        assert!(
            start.elapsed() < ACCEPT_WAIT,
            "esperó de más: {:?}",
            start.elapsed()
        );
    }

    #[tokio::test]
    async fn a_phone_without_tickets_still_connects() {
        let pc = Arc::new(Identity::generate().expect("pc"));
        let phone = Identity::generate().expect("cel");
        let addr = phone_server(&phone, allow(vec![pc.fingerprint]), 0).await;
        Transport::new(pc)
            .connect(addr, Some(phone.fingerprint), Duration::from_secs(2))
            .await
            .expect("conectar");
    }

    #[tokio::test]
    async fn closed_port_is_refused() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
        let addr = listener.local_addr().expect("addr");
        drop(listener);
        let transport = Transport::new(Arc::new(Identity::generate().expect("pc")));
        let error = transport
            .connect(addr, None, Duration::from_secs(2))
            .await
            .err();
        assert_eq!(error, Some(ConnectError::Refused));
    }
}

//! The TCP and TLS transport: `tcp://host:2375` (plain) and `tcp://host:2376` with TLS (CA, client certificate and key, verification on or off).
//!
//! TLS is rustls (the `ring` provider; never OpenSSL) driven over `async-io` sockets through `futures-rustls`, so no executor is named.
//! The files are the ones the Docker CLI reads from `DOCKER_CERT_PATH`: `ca.pem`, `cert.pem`, `key.pem` ([`TlsConfig::from_dir`]).
//!
//! # How a failure reads (the code, and why)
//!
//! | failure | code |
//! |---|---|
//! | nobody listens, the host is not found, the network is down | `docker-unreachable` "Cannot reach Docker at tcp://host:2376: connection refused" |
//! | no answer in time, in the connect or in the handshake | `timeout` |
//! | the server's certificate is not trusted: wrong CA, expired, made for another name | `host-key-unknown`: the server could not be proven to be the right one. It is never skipped unless the user turns verification off |
//! | the server refuses our client certificate, or wants one and none was given | `auth-failed` (with TLS 1.3 the server says so on the first exchange, not in the handshake, so `send` and `receive` map it too) |
//! | a CA, certificate or key that cannot be read | `invalid-input` |
//!
//! Verification off ([`TlsConfig::skip_verification`]) is the Docker CLI's `--tlsverify=false` with a certificate: the traffic is encrypted but
//! the server is not proven. It is a choice of the user for one target, shown as such by the caller.
//!
//! Spec: none yet (new in v0.3); the cases are in `docs/test-cases-tls.md`. Swift counterpart: none.

use super::{with_timeout, ByteStream, StreamHandle, Transport};
use crate::docker::errors;
use async_io::Async;
use async_lock::Mutex;
use async_trait::async_trait;
use desk_model::{DeskError, DeskResult, ErrorCode};
use futures_lite::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf};
use futures_rustls::TlsConnector;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::CryptoProvider;
use rustls::{
    AlertDescription, CertificateError, ClientConfig, DigitallySignedStruct, Error as TlsError,
    RootCertStore, SignatureScheme,
};
use rustls_pki_types::pem::PemObject;
use rustls_pki_types::{CertificateDer, PrivateKeyDer, ServerName, UnixTime};
use std::io::ErrorKind;
use std::net::{IpAddr, Shutdown, SocketAddr, TcpStream, ToSocketAddrs};
use std::path::Path;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::task::{Context, Poll};
use std::time::Duration;

/// The default port of the unencrypted Docker TCP endpoint.
pub const DEFAULT_PORT: u16 = 2375;

/// Splits `tcp://host[:port]` into the host (without `[]` around an IPv6 address) and the port (2375 when absent).
pub fn parse_tcp_endpoint(endpoint: &str) -> DeskResult<(String, u16)> {
    let bad = |why: &str| {
        DeskError::new(
            ErrorCode::InvalidInput,
            format!("\"{endpoint}\" is not a Docker TCP address: {why}"),
        )
        .with_recovery("Use the form tcp://host:2376")
    };
    let rest = endpoint
        .strip_prefix("tcp://")
        .ok_or_else(|| bad("it does not start with tcp://"))?;
    let rest = rest.trim_end_matches('/');
    let (host, port) = if let Some(inner) = rest.strip_prefix('[') {
        let (host, after) = inner
            .split_once(']')
            .ok_or_else(|| bad("the closing ] is missing"))?;
        (host, after.strip_prefix(':'))
    } else {
        match rest.rsplit_once(':') {
            Some((host, port)) => (host, Some(port)),
            None => (rest, None),
        }
    };
    if host.is_empty() {
        return Err(bad("the host is missing"));
    }
    let port = match port {
        None => DEFAULT_PORT,
        Some(text) => text
            .parse::<u16>()
            .ok()
            .filter(|p| *p != 0)
            .ok_or_else(|| bad("the port is not a number from 1 to 65535"))?,
    };
    Ok((host.to_string(), port))
}

/// The TLS settings of one endpoint.
#[derive(Clone, Default)]
pub struct TlsConfig {
    ca: Option<Vec<u8>>,
    client: Option<(Vec<u8>, Vec<u8>)>,
    skip_verification: bool,
}

impl std::fmt::Debug for TlsConfig {
    // Never prints a key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TlsConfig")
            .field("ca", &self.ca.is_some())
            .field("client_certificate", &self.client.is_some())
            .field("skip_verification", &self.skip_verification)
            .finish()
    }
}

impl TlsConfig {
    /// Verification on, trusting the system's certificate authorities, no client certificate.
    pub fn new() -> Self {
        Self::default()
    }

    /// Trust only this CA (PEM, one or more certificates) instead of the system's.
    pub fn with_ca_pem(mut self, pem: impl Into<Vec<u8>>) -> Self {
        self.ca = Some(pem.into());
        self
    }

    /// The client certificate chain and its private key (PEM).
    pub fn with_client_pem(mut self, cert: impl Into<Vec<u8>>, key: impl Into<Vec<u8>>) -> Self {
        self.client = Some((cert.into(), key.into()));
        self
    }

    /// Do not verify the server's certificate (encrypted, but the server is not proven).
    pub fn skip_verification(mut self) -> Self {
        self.skip_verification = true;
        self
    }

    /// Reads the Docker CLI's folder: `ca.pem` (optional: the system's CAs are used without it), `cert.pem` and `key.pem` (both or none).
    pub fn from_dir(dir: &Path) -> DeskResult<Self> {
        let read = |name: &str| -> DeskResult<Option<Vec<u8>>> {
            let path = dir.join(name);
            match std::fs::read(&path) {
                Ok(bytes) => Ok(Some(bytes)),
                Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
                Err(e) => Err(invalid(&format!("{} cannot be read ({e})", path.display()))),
            }
        };
        let mut config = Self::new();
        config.ca = read("ca.pem")?;
        match (read("cert.pem")?, read("key.pem")?) {
            (Some(cert), Some(key)) => config.client = Some((cert, key)),
            (None, None) => {}
            (Some(_), None) => {
                return Err(invalid(&format!(
                    "{} has cert.pem but no key.pem",
                    dir.display()
                )))
            }
            (None, Some(_)) => {
                return Err(invalid(&format!(
                    "{} has key.pem but no cert.pem",
                    dir.display()
                )))
            }
        }
        Ok(config)
    }

    fn client_config(&self) -> DeskResult<Arc<ClientConfig>> {
        // The ring provider has no post-quantum groups (the reason for the deprecation); Docker engines do not use them.
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        let builder = ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .map_err(|e| invalid(&format!("TLS cannot start: {e}")))?;
        let builder = if self.skip_verification {
            builder
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(AcceptAnyServer(provider)))
        } else {
            let mut roots = RootCertStore::empty();
            match &self.ca {
                Some(pem) => {
                    let certs = CertificateDer::pem_slice_iter(pem)
                        .collect::<Result<Vec<_>, _>>()
                        .map_err(|e| {
                            invalid(&format!("the CA certificate is not valid PEM ({e})"))
                        })?;
                    if certs.is_empty() {
                        return Err(invalid("the CA file holds no certificate"));
                    }
                    for cert in certs {
                        roots.add(cert).map_err(|e| {
                            invalid(&format!("the CA certificate is not usable ({e})"))
                        })?;
                    }
                }
                None => {
                    let found = rustls_native_certs::load_native_certs();
                    roots.add_parsable_certificates(found.certs);
                }
            }
            builder.with_root_certificates(roots)
        };
        let config = match &self.client {
            None => builder.with_no_client_auth(),
            Some((cert, key)) => {
                let chain = CertificateDer::pem_slice_iter(cert)
                    .collect::<Result<Vec<_>, _>>()
                    .map_err(|e| {
                        invalid(&format!("the client certificate is not valid PEM ({e})"))
                    })?;
                if chain.is_empty() {
                    return Err(invalid("the client certificate file holds no certificate"));
                }
                let key = PrivateKeyDer::from_pem_slice(key)
                    .map_err(|e| invalid(&format!("the client key is not valid PEM ({e})")))?;
                builder.with_client_auth_cert(chain, key).map_err(|e| {
                    invalid(&format!(
                        "the client key does not fit the certificate ({e})"
                    ))
                })?
            }
        };
        Ok(Arc::new(config))
    }
}

fn invalid(what: &str) -> DeskError {
    DeskError::new(ErrorCode::InvalidInput, format!("TLS settings: {what}"))
        .with_recovery("Check ca.pem, cert.pem and key.pem of this target")
}

/// The verifier of "verification off": every certificate is accepted. Only built by [`TlsConfig::skip_verification`].
#[derive(Debug)]
struct AcceptAnyServer(Arc<CryptoProvider>);

impl ServerCertVerifier for AcceptAnyServer {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, TlsError> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, TlsError> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

/// A Docker engine on `tcp://host:port`, with TLS or without.
#[derive(Clone)]
pub struct TlsTransport {
    host: String,
    port: u16,
    tls: Option<(Arc<ClientConfig>, ServerName<'static>)>,
    connect_timeout: Duration,
}

impl std::fmt::Debug for TlsTransport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TlsTransport")
            .field("endpoint", &self.endpoint())
            .field("tls", &self.tls.is_some())
            .finish()
    }
}

impl TlsTransport {
    /// `tcp://host:port` with TLS. Fails with `invalid-input` when a file of `config` cannot be used.
    pub fn new(host: &str, port: u16, config: &TlsConfig) -> DeskResult<Self> {
        let server_name = ServerName::try_from(host.to_string()).map_err(|_| {
            DeskError::new(
                ErrorCode::InvalidInput,
                format!("\"{host}\" is not a valid host name or address"),
            )
        })?;
        Ok(Self {
            host: host.to_string(),
            port,
            tls: Some((config.client_config()?, server_name)),
            connect_timeout: Duration::from_secs(5),
        })
    }

    /// `tcp://host:port` without TLS (the engine's plain port, 2375).
    pub fn plain(host: &str, port: u16) -> Self {
        Self {
            host: host.to_string(),
            port,
            tls: None,
            connect_timeout: Duration::from_secs(5),
        }
    }

    /// From an endpoint such as `tcp://host:2376`; TLS when `config` is given.
    pub fn from_endpoint(endpoint: &str, config: Option<&TlsConfig>) -> DeskResult<Self> {
        let (host, port) = parse_tcp_endpoint(endpoint)?;
        match config {
            Some(config) => Self::new(&host, port, config),
            None => Ok(Self::plain(&host, port)),
        }
    }

    /// The time allowed for the TCP connect and the TLS handshake together (5 seconds by default).
    pub fn with_connect_timeout(mut self, timeout: Duration) -> Self {
        self.connect_timeout = timeout;
        self
    }

    fn endpoint(&self) -> String {
        if self.host.contains(':') {
            format!("tcp://[{}]:{}", self.host, self.port)
        } else {
            format!("tcp://{}:{}", self.host, self.port)
        }
    }

    async fn open(&self) -> DeskResult<StreamHandle> {
        let endpoint = self.endpoint();
        let addresses = resolve(&self.host, self.port)
            .await
            .map_err(|why| errors::socket_unavailable(&endpoint, &why))?;
        let socket = connect_any(&addresses)
            .await
            .map_err(|why| errors::socket_unavailable(&endpoint, &why))?;
        let socket = Arc::new(socket);
        match &self.tls {
            None => Ok(Arc::new(IoByteStream::new(Shared(socket.clone()), socket))),
            Some((config, name)) => {
                let tls = TlsConnector::from(config.clone())
                    .connect(name.clone(), Shared(socket.clone()))
                    .await
                    .map_err(|e| map_io_error(&e, &endpoint))?;
                Ok(Arc::new(IoByteStream::new(tls, socket)))
            }
        }
    }
}

#[async_trait]
impl Transport for TlsTransport {
    async fn connect(&self) -> DeskResult<StreamHandle> {
        match with_timeout(self.connect_timeout, self.open()).await {
            Some(result) => result,
            None => Err(errors::engine_timeout(self.connect_timeout)),
        }
    }

    fn describe(&self) -> String {
        if self.tls.is_some() {
            format!("{} (TLS)", self.endpoint())
        } else {
            self.endpoint()
        }
    }
}

/// The addresses of `host`. An address literal is used as it is; a name is looked up on a helper thread (the system's resolver blocks).
async fn resolve(host: &str, port: u16) -> Result<Vec<SocketAddr>, String> {
    if let Ok(ip) = host.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(ip, port)]);
    }
    let (tx, rx) = async_channel::bounded(1);
    let name = host.to_string();
    std::thread::spawn(move || {
        let _ = tx.send_blocking(
            (name.as_str(), port)
                .to_socket_addrs()
                .map(|found| found.collect::<Vec<_>>()),
        );
    });
    match rx.recv().await {
        Ok(Ok(found)) if !found.is_empty() => Ok(found),
        _ => Err("host not found".to_string()),
    }
}

async fn connect_any(addresses: &[SocketAddr]) -> Result<Async<TcpStream>, String> {
    let mut last = "host not found".to_string();
    for address in addresses {
        match Async::<TcpStream>::connect(*address).await {
            Ok(stream) => {
                let _ = stream.get_ref().set_nodelay(true);
                return Ok(stream);
            }
            Err(e) => last = errors::io_reason(&e),
        }
    }
    Err(last)
}

/// Maps an I/O error that may carry a rustls error to the code of the table in the module's docs.
fn map_io_error(error: &std::io::Error, endpoint: &str) -> DeskError {
    let tls = error
        .get_ref()
        .and_then(|inner| inner.downcast_ref::<TlsError>());
    match tls {
        Some(TlsError::InvalidCertificate(problem)) => untrusted_server(endpoint, problem),
        Some(TlsError::AlertReceived(alert)) => match alert {
            AlertDescription::BadCertificate
            | AlertDescription::CertificateRequired
            | AlertDescription::UnknownCA
            | AlertDescription::CertificateUnknown
            | AlertDescription::CertificateExpired
            | AlertDescription::CertificateRevoked
            | AlertDescription::UnsupportedCertificate
            | AlertDescription::AccessDenied
            | AlertDescription::DecryptError
            | AlertDescription::HandshakeFailure => DeskError::new(
                ErrorCode::AuthFailed,
                format!(
                    "Docker at {endpoint} did not accept the client certificate ({})",
                    alert_words(alert)
                ),
            )
            .with_recovery("Check cert.pem and key.pem: the engine's CA must have signed them"),
            _ => handshake_failed(
                endpoint,
                &format!("the engine sent \"{}\"", alert_words(alert)),
            ),
        },
        Some(other) => handshake_failed(endpoint, &other.to_string()),
        None if error.kind() == ErrorKind::TimedOut => {
            errors::engine_timeout(Duration::from_secs(5))
        }
        None if error.kind() == ErrorKind::UnexpectedEof => handshake_failed(
            endpoint,
            "the connection closed during the handshake; is this a plain (non-TLS) port?",
        ),
        None => errors::socket_unavailable(endpoint, &errors::io_reason(error)),
    }
}

fn alert_words(alert: &AlertDescription) -> String {
    format!("{alert:?}")
}

fn untrusted_server(endpoint: &str, problem: &CertificateError) -> DeskError {
    let (why, hint) = match problem {
        CertificateError::UnknownIssuer => (
            "its certificate was not signed by the CA you gave".to_string(),
            "Use the CA that signed the engine's certificate (ca.pem)",
        ),
        CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => (
            "its certificate is made for another name".to_string(),
            "Connect with the name in the engine's certificate, or reissue it for this address",
        ),
        CertificateError::Expired | CertificateError::ExpiredContext { .. } => (
            "its certificate has expired".to_string(),
            "Renew the engine's certificate",
        ),
        CertificateError::NotValidYet | CertificateError::NotValidYetContext { .. } => (
            "its certificate is not valid yet (check the clock of this Mac and of the engine)"
                .to_string(),
            "Check the clocks",
        ),
        CertificateError::Revoked => (
            "its certificate was revoked".to_string(),
            "Ask for a new certificate",
        ),
        other => (
            format!("its certificate is not acceptable ({other:?})"),
            "Check the engine's certificate and the CA",
        ),
    };
    DeskError::new(
        ErrorCode::HostKeyUnknown,
        format!("Docker at {endpoint} could not be verified: {why}"),
    )
    .with_recovery(hint)
}

fn handshake_failed(endpoint: &str, why: &str) -> DeskError {
    DeskError::new(
        ErrorCode::DockerUnreachable,
        format!("Cannot reach Docker at {endpoint}: the secure connection failed ({why})"),
    )
    .with_recovery("Check that the port is the engine's TLS port (2376) and try again")
}

/// The socket as `AsyncRead + AsyncWrite` while another handle to it stays outside (to shut it down from `close`).
struct Shared(Arc<Async<TcpStream>>);

impl AsyncRead for Shared {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut [u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut &*self.0).poll_read(cx, buf)
    }
}

impl AsyncWrite for Shared {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut &*self.0).poll_write(cx, buf)
    }
    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut &*self.0).poll_flush(cx)
    }
    fn poll_close(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut &*self.0).poll_close(cx)
    }
}

/// One open connection, plain or TLS: the two halves are locked apart so a write never waits for a read.
struct IoByteStream<T> {
    reader: Mutex<ReadHalf<T>>,
    writer: Mutex<WriteHalf<T>>,
    socket: Arc<Async<TcpStream>>,
    closed: AtomicBool,
    peer: String,
}

impl<T: AsyncRead + AsyncWrite + Unpin> IoByteStream<T> {
    fn new(io: T, socket: Arc<Async<TcpStream>>) -> Self {
        let peer = socket
            .get_ref()
            .peer_addr()
            .map(|a| format!("tcp://{a}"))
            .unwrap_or_else(|_| "tcp".to_string());
        let (reader, writer) = futures_lite::io::split(io);
        Self {
            reader: Mutex::new(reader),
            writer: Mutex::new(writer),
            socket,
            closed: AtomicBool::new(false),
            peer,
        }
    }
}

#[async_trait]
impl<T: AsyncRead + AsyncWrite + Unpin + Send + 'static> ByteStream for IoByteStream<T> {
    async fn send(&self, bytes: &[u8]) -> DeskResult<()> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(errors::connection_closed());
        }
        let mut writer = self.writer.lock().await;
        let result = async {
            writer.write_all(bytes).await?;
            writer.flush().await
        }
        .await;
        result.map_err(
            |e| match e.get_ref().and_then(|i| i.downcast_ref::<TlsError>()) {
                Some(_) => map_io_error(&e, &self.peer),
                None => errors::connection_closed(),
            },
        )
    }

    async fn receive(&self) -> DeskResult<Option<Vec<u8>>> {
        if self.closed.load(Ordering::SeqCst) {
            return Ok(None);
        }
        let mut buffer = vec![0u8; 64 * 1024];
        let mut reader = self.reader.lock().await;
        match reader.read(&mut buffer).await {
            Ok(0) => Ok(None),
            Ok(n) => {
                buffer.truncate(n);
                Ok(Some(buffer))
            }
            Err(_) if self.closed.load(Ordering::SeqCst) => Ok(None),
            // A peer that closes the socket without a TLS close_notify (Docker's daemon does): the end of the stream.
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => Ok(None),
            Err(e) => Err(
                match e.get_ref().and_then(|i| i.downcast_ref::<TlsError>()) {
                    Some(_) => map_io_error(&e, &self.peer),
                    None => errors::connection_closed(),
                },
            ),
        }
    }

    fn close(&self) {
        if !self.closed.swap(true, Ordering::SeqCst) {
            let _ = self.socket.get_ref().shutdown(Shutdown::Both);
        }
    }
}

impl<T> Drop for IoByteStream<T> {
    fn drop(&mut self) {
        if !self.closed.swap(true, Ordering::SeqCst) {
            let _ = self.socket.get_ref().shutdown(Shutdown::Both);
        }
    }
}

#[cfg(test)]
mod tests {
    //! Cases of `docs/test-cases-tls.md`: a CA made here with `rcgen`, and TLS servers on 127.0.0.1 (never the owner's Docker).

    use super::*;
    use crate::docker::containers::{DockerContainers, StaticEngines};
    use crate::docker::http::DockerEngine;
    use desk_model::{Containers, TargetId};
    use rcgen::{
        BasicConstraints, CertificateParams, DnType, ExtendedKeyUsagePurpose, IsCa, KeyPair,
    };
    use rustls::server::WebPkiClientVerifier;
    use rustls::{ServerConfig, ServerConnection, StreamOwned};
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn run<T>(future: impl std::future::Future<Output = T>) -> T {
        futures_lite::future::block_on(future)
    }

    struct Ca {
        cert: rcgen::Certificate,
        key: KeyPair,
    }

    struct Leaf {
        cert_pem: String,
        key_pem: String,
    }

    impl Ca {
        fn new(name: &str) -> Ca {
            let mut params = CertificateParams::new(vec![]).unwrap();
            params.distinguished_name.push(DnType::CommonName, name);
            params.is_ca = IsCa::Ca(BasicConstraints::Unconstrained);
            let key = KeyPair::generate().unwrap();
            let cert = params.self_signed(&key).unwrap();
            Ca { cert, key }
        }

        fn pem(&self) -> String {
            self.cert.pem()
        }

        fn issue(&self, names: &[&str], purpose: ExtendedKeyUsagePurpose) -> Leaf {
            self.issue_with(names, purpose, |_| {})
        }

        fn issue_with(
            &self,
            names: &[&str],
            purpose: ExtendedKeyUsagePurpose,
            tweak: impl FnOnce(&mut CertificateParams),
        ) -> Leaf {
            let mut params =
                CertificateParams::new(names.iter().map(|n| n.to_string()).collect::<Vec<_>>())
                    .unwrap();
            params.extended_key_usages = vec![purpose];
            tweak(&mut params);
            let key = KeyPair::generate().unwrap();
            let cert = params.signed_by(&key, &self.cert, &self.key).unwrap();
            Leaf {
                cert_pem: cert.pem(),
                key_pem: key.serialize_pem(),
            }
        }

        fn server(&self) -> Leaf {
            self.issue(
                &["localhost", "127.0.0.1"],
                ExtendedKeyUsagePurpose::ServerAuth,
            )
        }

        fn client(&self) -> Leaf {
            self.issue(&["desk-client"], ExtendedKeyUsagePurpose::ClientAuth)
        }
    }

    fn provider() -> Arc<CryptoProvider> {
        #[allow(deprecated)]
        Arc::new(rustls::crypto::ring::default_provider())
    }

    /// The server side: `leaf` as its certificate; client certificates checked against `client_ca` (required) when given.
    fn server_config(leaf: &Leaf, client_ca: Option<&Ca>) -> Arc<ServerConfig> {
        let chain = CertificateDer::pem_slice_iter(leaf.cert_pem.as_bytes())
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        let key = PrivateKeyDer::from_pem_slice(leaf.key_pem.as_bytes()).unwrap();
        let builder = ServerConfig::builder_with_provider(provider())
            .with_safe_default_protocol_versions()
            .unwrap();
        let builder = match client_ca {
            None => builder.with_no_client_auth(),
            Some(ca) => {
                let mut roots = RootCertStore::empty();
                roots
                    .add(CertificateDer::from_pem_slice(ca.pem().as_bytes()).unwrap())
                    .unwrap();
                let verifier =
                    WebPkiClientVerifier::builder_with_provider(Arc::new(roots), provider())
                        .build()
                        .unwrap();
                builder.with_client_cert_verifier(verifier)
            }
        };
        Arc::new(builder.with_single_cert(chain, key).unwrap())
    }

    type ServerStream = StreamOwned<ServerConnection, std::net::TcpStream>;

    /// A TLS server on a free port; every connection runs `handler` on its own thread.
    fn tls_server(
        config: Arc<ServerConfig>,
        handler: impl Fn(ServerStream) + Send + Sync + 'static,
    ) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let handler = Arc::new(handler);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(stream) = stream else { break };
                let handler = handler.clone();
                let config = config.clone();
                std::thread::spawn(move || {
                    let connection = ServerConnection::new(config).unwrap();
                    handler(StreamOwned::new(connection, stream));
                });
            }
        });
        port
    }

    /// Reads one request head from the decrypted stream; `None` when the handshake or the read failed.
    fn read_head(stream: &mut ServerStream) -> Option<String> {
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            match stream.read(&mut byte) {
                Ok(1) => head.push(byte[0]),
                _ => return None,
            }
        }
        Some(String::from_utf8_lossy(&head).to_string())
    }

    fn answer(stream: &mut ServerStream, body: &str) {
        let text = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(text.as_bytes());
        let _ = stream.flush();
        stream.conn.send_close_notify();
        let _ = stream.flush();
    }

    fn golden(file: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures/golden/docker")
            .join(file);
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    /// An engine that answers `/version` and the container list from the golden files.
    fn engine_handler() -> impl Fn(ServerStream) + Send + Sync + 'static {
        let version = golden("version.json");
        let containers = golden("containers.json");
        move |mut stream| {
            if let Some(head) = read_head(&mut stream) {
                let target = head.split_whitespace().nth(1).unwrap_or("").to_string();
                if target == "/version" {
                    answer(&mut stream, &version);
                } else if target.contains("/containers/json") {
                    answer(&mut stream, &containers);
                } else {
                    answer(&mut stream, "{}");
                }
            }
        }
    }

    /// Echoes everything it reads, until the peer closes.
    fn echo(mut stream: ServerStream) {
        let mut buf = [0u8; 4096];
        loop {
            match stream.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(n) => {
                    if stream
                        .write_all(&buf[..n])
                        .and_then(|_| stream.flush())
                        .is_err()
                    {
                        break;
                    }
                }
            }
        }
    }

    fn transport(port: u16, config: &TlsConfig) -> TlsTransport {
        TlsTransport::new("127.0.0.1", port, config).unwrap()
    }

    fn mutual_config(ca: &Ca, client: &Leaf) -> TlsConfig {
        TlsConfig::new()
            .with_ca_pem(ca.pem())
            .with_client_pem(client.cert_pem.clone(), client.key_pem.clone())
    }

    fn collect(stream: &StreamHandle, wanted: usize) -> Vec<u8> {
        let mut got = Vec::new();
        while got.len() < wanted {
            match run(stream.receive()).unwrap() {
                Some(bytes) => got.extend(bytes),
                None => break,
            }
        }
        got
    }

    /// The first exchange over the connection: with TLS 1.3 a refused client certificate shows here.
    fn first_exchange(transport: &TlsTransport) -> DeskResult<Option<Vec<u8>>> {
        run(async {
            let stream = transport.connect().await?;
            stream.send(b"ping").await?;
            stream.receive().await
        })
    }

    #[test]
    fn case_tls_01_list_containers_over_mutual_tls() {
        let ca = Ca::new("test ca");
        let server = ca.server();
        let client = ca.client();
        let port = tls_server(server_config(&server, Some(&ca)), engine_handler());
        let transport = transport(port, &mutual_config(&ca, &client));
        assert_eq!(
            transport.describe(),
            format!("tcp://127.0.0.1:{port} (TLS)")
        );
        let engine = Arc::new(DockerEngine::new(Arc::new(transport)));
        let target = TargetId::new("docker/tls");
        let docker =
            DockerContainers::new(Arc::new(StaticEngines::new().with(target.clone(), engine)));
        let list = run(Containers::list(&docker, &target)).unwrap();
        assert!(!list.is_empty());
        assert!(list.iter().all(|c| !c.id.is_empty() && !c.name.is_empty()));
    }

    #[test]
    fn case_tls_02_verify_off_accepts_an_unknown_server() {
        let other = Ca::new("nobody trusts this");
        let server = other.server();
        let port = tls_server(server_config(&server, None), echo);
        let verified = transport(
            port,
            &TlsConfig::new().with_ca_pem(Ca::new("another").pem()),
        );
        assert!(run(verified.connect()).is_err());
        let transport = transport(port, &TlsConfig::new().skip_verification());
        let stream = run(transport.connect()).unwrap();
        run(stream.send(b"hello")).unwrap();
        assert_eq!(collect(&stream, 5), b"hello");
    }

    #[test]
    fn case_tls_03_wrong_ca_is_host_key_unknown() {
        let real = Ca::new("the engine's ca");
        let server = real.server();
        let port = tls_server(server_config(&server, None), echo);
        let wrong = Ca::new("some other ca");
        let error = run(transport(port, &TlsConfig::new().with_ca_pem(wrong.pem())).connect())
            .err()
            .unwrap();
        assert_eq!(error.code, ErrorCode::HostKeyUnknown, "{error}");
        assert!(
            error.message.contains(&format!("tcp://127.0.0.1:{port}")),
            "{error}"
        );
        assert!(
            error.message.contains("not signed by the CA you gave"),
            "{error}"
        );
        assert!(error.recovery.is_some());
        // Not a Rust debug dump: plain words.
        assert!(!error.message.contains("UnknownIssuer"), "{error}");
    }

    #[test]
    fn case_tls_04_wrong_name_is_host_key_unknown() {
        let ca = Ca::new("test ca");
        let server = ca.issue(
            &["engine.example.test"],
            ExtendedKeyUsagePurpose::ServerAuth,
        );
        let port = tls_server(server_config(&server, None), echo);
        let error = run(transport(port, &TlsConfig::new().with_ca_pem(ca.pem())).connect())
            .err()
            .unwrap();
        assert_eq!(error.code, ErrorCode::HostKeyUnknown, "{error}");
        assert!(error.message.contains("another name"), "{error}");
        // The expired case reads the same way.
        let expired = ca.issue_with(
            &["127.0.0.1"],
            ExtendedKeyUsagePurpose::ServerAuth,
            |params| {
                params.not_before = rcgen::date_time_ymd(2020, 1, 1);
                params.not_after = rcgen::date_time_ymd(2021, 1, 1);
            },
        );
        let port = tls_server(server_config(&expired, None), echo);
        let error = run(transport(port, &TlsConfig::new().with_ca_pem(ca.pem())).connect())
            .err()
            .unwrap();
        assert_eq!(error.code, ErrorCode::HostKeyUnknown, "{error}");
        assert!(error.message.contains("expired"), "{error}");
    }

    #[test]
    fn case_tls_05_missing_client_certificate_is_auth_failed() {
        let ca = Ca::new("test ca");
        let server = ca.server();
        let port = tls_server(server_config(&server, Some(&ca)), echo);
        let transport = transport(port, &TlsConfig::new().with_ca_pem(ca.pem()));
        let error = first_exchange(&transport).err().unwrap();
        assert_eq!(error.code, ErrorCode::AuthFailed, "{error}");
        assert!(error.message.contains("client certificate"), "{error}");
        assert!(error.recovery.is_some());
    }

    #[test]
    fn case_tls_06_untrusted_client_certificate_is_auth_failed() {
        let ca = Ca::new("test ca");
        let server = ca.server();
        let port = tls_server(server_config(&server, Some(&ca)), echo);
        let stranger = Ca::new("stranger").client();
        let transport = transport(port, &mutual_config(&ca, &stranger));
        let error = first_exchange(&transport).err().unwrap();
        assert_eq!(error.code, ErrorCode::AuthFailed, "{error}");
    }

    #[test]
    fn case_tls_07_refused_is_docker_unreachable() {
        let port = {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            listener.local_addr().unwrap().port()
        };
        let secure = transport(port, &TlsConfig::new().skip_verification());
        let error = run(secure.connect()).err().unwrap();
        assert_eq!(error.code, ErrorCode::DockerUnreachable);
        assert!(error.message.contains("connection refused"), "{error}");
        assert!(
            error.message.contains(&format!("tcp://127.0.0.1:{port}")),
            "{error}"
        );
        let error = run(TlsTransport::plain("127.0.0.1", port).connect())
            .err()
            .unwrap();
        assert_eq!(error.code, ErrorCode::DockerUnreachable);
        // A name that does not exist.
        let error = run(TlsTransport::plain("no-such-host.invalid", 2375).connect())
            .err()
            .unwrap();
        assert_eq!(error.code, ErrorCode::DockerUnreachable);
        assert!(error.message.contains("host not found"), "{error}");
    }

    #[test]
    fn case_tls_08_silent_server_times_out() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let mut held = Vec::new();
            for stream in listener.incoming().flatten() {
                held.push(stream); // accepts, never answers
            }
        });
        let transport = transport(port, &TlsConfig::new().skip_verification())
            .with_connect_timeout(Duration::from_millis(300));
        let started = std::time::Instant::now();
        let error = run(transport.connect()).err().unwrap();
        assert_eq!(error.code, ErrorCode::Timeout, "{error}");
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn case_tls_09_bad_files_are_invalid_input() {
        let ca = Ca::new("test ca");
        let client = ca.client();
        let bad = |config: TlsConfig| TlsTransport::new("127.0.0.1", 2376, &config).err().unwrap();
        let error = bad(TlsConfig::new().with_ca_pem("not a certificate"));
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(error.message.contains("CA"), "{error}");
        let error = bad(TlsConfig::new()
            .with_ca_pem(ca.pem())
            .with_client_pem("junk", client.key_pem.clone()));
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(error.message.contains("client certificate"), "{error}");
        let error = bad(TlsConfig::new()
            .with_ca_pem(ca.pem())
            .with_client_pem(client.cert_pem.clone(), "junk"));
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(error.message.contains("client key"), "{error}");
        // A key of another certificate is refused too, and a key never shows in a debug print.
        let other = ca.client();
        let config = TlsConfig::new()
            .with_ca_pem(ca.pem())
            .with_client_pem(client.cert_pem.clone(), other.key_pem);
        assert!(!format!("{config:?}").contains("PRIVATE"));
        assert_eq!(bad(config).code, ErrorCode::InvalidInput);
        // A folder with a certificate and no key.
        let dir = temp_dir("half");
        std::fs::write(dir.join("cert.pem"), &client.cert_pem).unwrap();
        let error = TlsConfig::from_dir(&dir).err().unwrap();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert!(error.message.contains("no key.pem"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
        let error = TlsTransport::new("bad host!", 2376, &TlsConfig::new())
            .err()
            .unwrap();
        assert_eq!(error.code, ErrorCode::InvalidInput);
    }

    #[test]
    fn case_tls_10_plain_tcp_round_trip() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 16];
            let n = s.read(&mut buf).unwrap();
            s.write_all(&buf[..n]).unwrap();
            s.write_all(b"!").unwrap();
        });
        let transport = TlsTransport::plain("127.0.0.1", port);
        assert_eq!(transport.describe(), format!("tcp://127.0.0.1:{port}"));
        let stream = run(transport.connect()).unwrap();
        run(stream.send(b"ping")).unwrap();
        assert_eq!(collect(&stream, 5), b"ping!");
        assert_eq!(run(stream.receive()).unwrap(), None);
    }

    #[test]
    fn case_tls_11_close_ends_a_pending_receive() {
        let ca = Ca::new("test ca");
        let server = ca.server();
        let port = tls_server(server_config(&server, None), |mut stream| {
            let _ = read_head(&mut stream); // holds the connection, says nothing
        });
        let transport = transport(port, &TlsConfig::new().with_ca_pem(ca.pem()));
        let stream = run(transport.connect()).unwrap();
        let closer = stream.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            closer.close();
            closer.close(); // idempotent
        });
        let result = run(with_timeout(Duration::from_secs(5), stream.receive()));
        assert_eq!(result.expect("receive ended").unwrap(), None);
        assert!(run(stream.send(b"x")).is_err());
    }

    #[test]
    fn case_tls_12_send_and_receive_at_the_same_time() {
        let ca = Ca::new("test ca");
        let server = ca.server();
        let port = tls_server(server_config(&server, None), echo);
        let transport = transport(port, &TlsConfig::new().with_ca_pem(ca.pem()));
        let stream = run(transport.connect()).unwrap();
        let payload: Vec<u8> = (0..300_000u32).map(|i| (i % 251) as u8).collect();
        let writer = stream.clone();
        let sent = payload.clone();
        let writing = std::thread::spawn(move || {
            for chunk in sent.chunks(7000) {
                run(writer.send(chunk)).unwrap();
            }
        });
        let got = collect(&stream, payload.len());
        writing.join().unwrap();
        assert_eq!(got.len(), payload.len());
        assert!(got == payload, "the echo differs");
    }

    #[test]
    fn case_tls_13_endpoints_parse() {
        assert_eq!(
            parse_tcp_endpoint("tcp://h").unwrap(),
            ("h".to_string(), 2375)
        );
        assert_eq!(
            parse_tcp_endpoint("tcp://h:2376").unwrap(),
            ("h".to_string(), 2376)
        );
        assert_eq!(
            parse_tcp_endpoint("tcp://[::1]:2376").unwrap(),
            ("::1".to_string(), 2376)
        );
        assert_eq!(
            parse_tcp_endpoint("tcp://[::1]").unwrap(),
            ("::1".to_string(), 2375)
        );
        assert_eq!(
            parse_tcp_endpoint("tcp://10.0.0.5:2376/").unwrap(),
            ("10.0.0.5".to_string(), 2376)
        );
        for bad in [
            "http://h",
            "tcp://",
            "tcp://h:x",
            "tcp://h:0",
            "tcp://h:99999",
            "tcp://[::1",
            "h:2376",
        ] {
            let error = parse_tcp_endpoint(bad)
                .err()
                .unwrap_or_else(|| panic!("{bad} parsed"));
            assert_eq!(error.code, ErrorCode::InvalidInput, "{bad}");
            assert!(error.message.contains(bad), "{error}");
        }
        let plain = TlsTransport::from_endpoint("tcp://h:2375", None).unwrap();
        assert_eq!(plain.describe(), "tcp://h:2375");
        let ipv6 = TlsTransport::from_endpoint(
            "tcp://[::1]:2376",
            Some(&TlsConfig::new().skip_verification()),
        )
        .unwrap();
        assert_eq!(ipv6.describe(), "tcp://[::1]:2376 (TLS)");
    }

    // ---------------------------------------------------------------------------------------------- the Swift package's fake-dockerd

    fn fake_binary() -> Option<std::path::PathBuf> {
        if let Ok(path) = std::env::var("FAKE_DOCKERD") {
            return Some(path.into());
        }
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.build/debug/fake-dockerd");
        path.exists().then_some(path)
    }

    struct Fake {
        child: std::process::Child,
        path: std::path::PathBuf,
    }

    impl Drop for Fake {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
            let _ = std::fs::remove_file(&self.path);
        }
    }

    fn temp_dir(label: &str) -> std::path::PathBuf {
        use std::sync::atomic::AtomicUsize;
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::path::PathBuf::from(format!("/tmp/dtls-{}-{n}-{label}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn case_tls_14_fake_dockerd_over_tls() {
        let Some(binary) = fake_binary() else {
            assert!(
                std::env::var("DESK_REQUIRE_FAKE_DOCKERD").is_err(),
                "fake-dockerd is not built (swift build --product fake-dockerd)"
            );
            eprintln!("SKIPPED: fake-dockerd is not built (swift build --product fake-dockerd)");
            return;
        };
        let dir = temp_dir("fake");
        let socket = dir.join("d.sock");
        let child = std::process::Command::new(binary)
            .args([
                "--socket",
                socket.to_str().unwrap(),
                "--scenario",
                "busy-20",
            ])
            .env("FAKE_DOCKER_TICK", "0.1")
            .env("HOME", &dir)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .expect("start fake-dockerd");
        let _fake = Fake {
            child,
            path: socket.clone(),
        };
        for _ in 0..200 {
            if std::os::unix::net::UnixStream::connect(&socket).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        // The TLS front: decrypts and forwards the bytes to fake-dockerd's unix socket, both ways.
        let ca = Ca::new("test ca");
        let server = ca.server();
        let client = ca.client();
        let upstream = socket.clone();
        let port = tls_server(server_config(&server, Some(&ca)), move |stream| {
            let Ok(mut back) = std::os::unix::net::UnixStream::connect(&upstream) else {
                return;
            };
            let mut reader_back = back.try_clone().unwrap();
            let shared = Arc::new(std::sync::Mutex::new(stream));
            let to_client = shared.clone();
            // The decrypted stream is not splittable: poll both directions on short reads.
            shared
                .lock()
                .unwrap()
                .sock
                .set_read_timeout(Some(Duration::from_millis(20)))
                .unwrap();
            reader_back
                .set_read_timeout(Some(Duration::from_millis(20)))
                .unwrap();
            let mut buf = vec![0u8; 16 * 1024];
            loop {
                let mut idle = true;
                match to_client.lock().unwrap().read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        idle = false;
                        if back.write_all(&buf[..n]).is_err() {
                            break;
                        }
                    }
                    Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                    Err(_) => break,
                }
                match reader_back.read(&mut buf) {
                    Ok(0) => break,
                    Ok(n) => {
                        idle = false;
                        let mut s = to_client.lock().unwrap();
                        if s.write_all(&buf[..n]).and_then(|_| s.flush()).is_err() {
                            break;
                        }
                    }
                    Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => {}
                    Err(_) => break,
                }
                if idle {
                    std::thread::sleep(Duration::from_millis(2));
                }
            }
        });
        let transport = transport(port, &mutual_config(&ca, &client));
        let engine = Arc::new(DockerEngine::new(Arc::new(transport)));
        let target = TargetId::new("docker/fake-tls");
        let docker =
            DockerContainers::new(Arc::new(StaticEngines::new().with(target.clone(), engine)));
        let all = run(Containers::list(&docker, &target)).unwrap();
        assert_eq!(all.len(), 20);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn case_tls_15_loads_the_docker_cert_folder() {
        let ca = Ca::new("test ca");
        let server = ca.server();
        let client = ca.client();
        let port = tls_server(server_config(&server, Some(&ca)), engine_handler());
        let dir = temp_dir("certs");
        std::fs::write(dir.join("ca.pem"), ca.pem()).unwrap();
        std::fs::write(dir.join("cert.pem"), &client.cert_pem).unwrap();
        std::fs::write(dir.join("key.pem"), &client.key_pem).unwrap();
        let config = TlsConfig::from_dir(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let transport = transport(port, &config);
        let engine = DockerEngine::new(Arc::new(transport));
        let version = run(engine.negotiate()).unwrap();
        assert!(version.0 == 1);
    }
}

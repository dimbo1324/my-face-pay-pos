use crate::ClientCertFingerprint;
use crate::tls::TlsPeer;
use axum::Router;
use axum::extract::ConnectInfo;
use axum::extract::Request;
use axum::middleware;
use axum::middleware::Next;
use axum::response::Response;
use std::net::SocketAddr;

/// Makes the TLS session's facts available to the handlers: the peer address (as plain
/// `ConnectInfo<SocketAddr>`) and, when the client presented a verified certificate, its
/// [`ClientCertFingerprint`]. Any fingerprint already in the request is discarded first, so
/// the value always comes from this connection's handshake. Serve the router with
/// `into_make_service_with_connect_info::<TlsPeer>()`; without it every request is refused.
pub fn with_tls_peer(router: Router) -> Router {
    router.layer(middleware::from_fn(expose_peer))
}

async fn expose_peer(
    ConnectInfo(peer): ConnectInfo<TlsPeer>,
    mut request: Request,
    next: Next,
) -> Response {
    let extensions = request.extensions_mut();

    extensions.remove::<ClientCertFingerprint>();
    extensions.insert(ConnectInfo::<SocketAddr>(peer.address()));

    if let Some(certificate) = peer.certificate() {
        extensions.insert(certificate.clone());
    }

    next.run(request).await
}

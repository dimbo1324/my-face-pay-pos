use axum::Router;
use axum::extract::ConnectInfo;
use axum::extract::Request;
use axum::extract::connect_info::Connected;
use axum::middleware;
use axum::middleware::Next;
use axum::response::Response;
use axum::serve::IncomingStream;
use axum::serve::Listener;
use std::io;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;
use std::task::Context;
use std::task::Poll;
use tokio::io::AsyncRead;
use tokio::io::AsyncWrite;
use tokio::io::ReadBuf;
use tokio::net::TcpListener;
use tokio::net::TcpStream;
use tokio::sync::OwnedSemaphorePermit;
use tokio::sync::Semaphore;

/// A plain TCP listener that holds at most `max_connections` connections open: the slot is
/// taken before `accept`, so over the limit new clients wait in the kernel backlog.
#[derive(Debug)]
pub(crate) struct LimitedListener {
    tcp: TcpListener,
    slots: Arc<Semaphore>,
}

impl LimitedListener {
    #[tracing::instrument(skip_all, fields(address = %address, max_connections))]
    pub(crate) async fn bind(
        address: &str,
        max_connections: usize,
    ) -> io::Result<Self> {
        Ok(Self {
            tcp: TcpListener::bind(address).await?,
            slots: Arc::new(Semaphore::new(max_connections)),
        })
    }
}

impl Listener for LimitedListener {
    type Io = SlottedStream;

    type Addr = PlainPeer;

    async fn accept(&mut self) -> (Self::Io, Self::Addr) {
        let Ok(slot) = Arc::clone(&self.slots).acquire_owned().await else {
            return std::future::pending().await;
        };

        loop {
            match self.tcp.accept().await {
                Ok((stream, remote)) => {
                    return (
                        SlottedStream {
                            stream,
                            _slot: slot,
                        },
                        PlainPeer(remote),
                    );
                }
                Err(error) => {
                    tracing::warn!(%error, "accepting a TCP connection failed");
                    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                }
            }
        }
    }

    fn local_addr(&self) -> io::Result<Self::Addr> {
        self.tcp.local_addr().map(PlainPeer)
    }
}

/// The remote address of a connection on the plain listener.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PlainPeer(SocketAddr);

impl Connected<IncomingStream<'_, LimitedListener>> for PlainPeer {
    fn connect_info(stream: IncomingStream<'_, LimitedListener>) -> Self {
        *stream.remote_addr()
    }
}

/// Exposes the peer address to handlers as plain `ConnectInfo<SocketAddr>`, as the TLS
/// listener's layer does. Serve the router with
/// `into_make_service_with_connect_info::<PlainPeer>()`.
pub(crate) fn with_plain_peer(router: Router) -> Router {
    router.layer(middleware::from_fn(expose_peer))
}

async fn expose_peer(
    ConnectInfo(peer): ConnectInfo<PlainPeer>,
    mut request: Request,
    next: Next,
) -> Response {
    request
        .extensions_mut()
        .insert(ConnectInfo::<SocketAddr>(peer.0));

    next.run(request).await
}

/// A TCP connection that holds one slot of its listener until it is dropped.
#[derive(Debug)]
pub(crate) struct SlottedStream {
    stream: TcpStream,
    _slot: OwnedSemaphorePermit,
}

impl AsyncRead for SlottedStream {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(context, buffer)
    }
}

impl AsyncWrite for SlottedStream {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(context, bytes)
    }

    fn poll_flush(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(context)
    }

    fn poll_shutdown(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(context)
    }
}

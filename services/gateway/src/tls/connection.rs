use crate::metrics::ConnectionClose;
use crate::metrics::TlsMetrics;
use std::future::Future;
use std::io;
use std::pin::Pin;
use std::task::Context;
use std::task::Poll;
use std::time::Duration;
use tokio::io::AsyncRead;
use tokio::io::AsyncWrite;
use tokio::io::ReadBuf;
use tokio::net::TcpStream;
use tokio::sync::OwnedSemaphorePermit;
use tokio::time::Instant;
use tokio::time::Sleep;
use tokio_rustls::server::TlsStream;

/// An established TLS connection that closes itself after `idle_timeout` without a single
/// byte moving in either direction, or once it is older than `max_age` however busy it is
/// (reads and writes then fail with `TimedOut`), and that holds one of the listener's connection
/// slots until it is dropped.
#[derive(Debug)]
pub struct TlsConnection {
    stream: TlsStream<TcpStream>,
    idle: Pin<Box<Sleep>>,
    idle_timeout: Duration,
    expired: Pin<Box<Sleep>>,
    _slot: OwnedSemaphorePermit,
    metrics: TlsMetrics,
    closed: bool,
}

impl TlsConnection {
    pub(crate) fn new(
        stream: TlsStream<TcpStream>,
        idle_timeout: Duration,
        max_age: Duration,
        slot: OwnedSemaphorePermit,
        metrics: TlsMetrics,
    ) -> Self {
        metrics.connection_opened();

        Self {
            stream,
            idle: Box::pin(tokio::time::sleep(idle_timeout)),
            idle_timeout,
            expired: Box::pin(tokio::time::sleep(max_age)),
            _slot: slot,
            metrics,
            closed: false,
        }
    }

    /// Counts the first time this connection is cut by a limit; later failing polls of the
    /// same connection are the same close.
    fn cut(
        &mut self,
        close: ConnectionClose,
    ) -> io::Error {
        if !self.closed {
            self.closed = true;
            self.metrics.connection_closed(close);
        }

        io::ErrorKind::TimedOut.into()
    }

    /// Passes a finished operation on, restarting the idle clock when it made progress. Past
    /// the maximum age every operation fails; a pending one also fails once the idle clock
    /// has run out.
    fn watch<T>(
        &mut self,
        context: &mut Context<'_>,
        poll: Poll<io::Result<T>>,
    ) -> Poll<io::Result<T>> {
        if self.expired.as_mut().poll(context).is_ready() {
            return Poll::Ready(Err(self.cut(ConnectionClose::MaxAge)));
        }

        match poll {
            Poll::Ready(result) => {
                if result.is_ok() {
                    self.idle.as_mut().reset(Instant::now() + self.idle_timeout);
                }

                Poll::Ready(result)
            }
            Poll::Pending => match self.idle.as_mut().poll(context) {
                Poll::Ready(()) => Poll::Ready(Err(self.cut(ConnectionClose::Idle))),
                Poll::Pending => Poll::Pending,
            },
        }
    }
}

impl Drop for TlsConnection {
    fn drop(&mut self) {
        self.metrics.connection_released();
    }
}

impl AsyncRead for TlsConnection {
    fn poll_read(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = &mut *self;
        let poll = Pin::new(&mut this.stream).poll_read(context, buffer);

        this.watch(context, poll)
    }
}

impl AsyncWrite for TlsConnection {
    fn poll_write(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<io::Result<usize>> {
        let this = &mut *self;
        let poll = Pin::new(&mut this.stream).poll_write(context, bytes);

        this.watch(context, poll)
    }

    fn poll_flush(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<io::Result<()>> {
        let this = &mut *self;
        let poll = Pin::new(&mut this.stream).poll_flush(context);

        this.watch(context, poll)
    }

    fn poll_shutdown(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
    ) -> Poll<io::Result<()>> {
        let this = &mut *self;
        let poll = Pin::new(&mut this.stream).poll_shutdown(context);

        this.watch(context, poll)
    }

    fn poll_write_vectored(
        mut self: Pin<&mut Self>,
        context: &mut Context<'_>,
        buffers: &[io::IoSlice<'_>],
    ) -> Poll<io::Result<usize>> {
        let this = &mut *self;
        let poll = Pin::new(&mut this.stream).poll_write_vectored(context, buffers);

        this.watch(context, poll)
    }

    fn is_write_vectored(&self) -> bool {
        self.stream.is_write_vectored()
    }
}

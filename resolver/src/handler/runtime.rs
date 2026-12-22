use futures::future::BoxFuture;
use hickory_proto::runtime::{RuntimeProvider, TokioRuntimeProvider, iocompat::AsyncIoTokioAsStd};
use socket2::SockRef;
use std::{io, net::SocketAddr, time::Duration};
use tokio::net::TcpSocket;

#[derive(Clone)]
pub(super) struct Egress {
    pub name: String,
    pub mark: u32,
}

impl Egress {
    fn apply(&self, socket: SockRef<'_>) -> io::Result<()> {
        socket.set_mark(self.mark)?;
        // A missing policy route must never fall through to a different device.
        socket.bind_device(Some(self.name.as_bytes()))
    }
}

#[derive(Clone, Default)]
pub(super) struct RoutingRuntime {
    pub egress: Option<Egress>,
    pub inner: TokioRuntimeProvider,
}

impl RuntimeProvider for RoutingRuntime {
    type Handle = <TokioRuntimeProvider as RuntimeProvider>::Handle;
    type Timer = <TokioRuntimeProvider as RuntimeProvider>::Timer;
    type Udp = <TokioRuntimeProvider as RuntimeProvider>::Udp;
    type Tcp = <TokioRuntimeProvider as RuntimeProvider>::Tcp;

    fn create_handle(&self) -> Self::Handle {
        self.inner.create_handle()
    }

    fn connect_tcp(
        &self,
        server: SocketAddr,
        bind: Option<SocketAddr>,
        wait: Option<Duration>,
    ) -> BoxFuture<'static, io::Result<Self::Tcp>> {
        let Some(egress) = self.egress.clone() else {
            return self.inner.connect_tcp(server, bind, wait);
        };
        Box::pin(async move {
            let socket = if server.is_ipv4() {
                TcpSocket::new_v4()?
            } else {
                TcpSocket::new_v6()?
            };
            egress.apply(SockRef::from(&socket))?;
            if let Some(addr) = bind {
                socket.bind(addr)?;
            }
            socket.set_nodelay(true)?;
            let stream = tokio::time::timeout(
                wait.unwrap_or(Duration::from_secs(5)),
                socket.connect(server),
            )
            .await??;
            Ok(AsyncIoTokioAsStd(stream))
        })
    }

    fn bind_udp(
        &self,
        local: SocketAddr,
        server: SocketAddr,
    ) -> BoxFuture<'static, io::Result<Self::Udp>> {
        let socket = self.inner.bind_udp(local, server);
        let Some(egress) = self.egress.clone() else {
            return socket;
        };
        Box::pin(async move {
            let socket = socket.await?;
            egress.apply(SockRef::from(&socket))?;
            Ok(socket)
        })
    }
}

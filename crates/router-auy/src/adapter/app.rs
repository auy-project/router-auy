use super::{
    Arc, Context, Infallible, Poll, Request, Response, RouteRegistry, Router, Service, SocketAddr,
};

/// Aplicação finalizada: um `Service<Request>` com política fechada.
#[derive(Clone)]
pub struct App {
    pub(crate) router: Router<()>,
    pub(crate) registry: Arc<RouteRegistry>,
}

impl App {
    /// Registry fechado.
    #[must_use]
    pub fn registry(&self) -> &RouteRegistry {
        &self.registry
    }

    /// Acesso interno ao `Router` para os testes do próprio crate.
    #[cfg(test)]
    pub(crate) fn into_axum(self) -> Router<()> {
        self.router
    }

    /// Serve o app em um listener já aberto.
    ///
    /// É o mesmo `Service` usado em processo, sem camadas extras. O IP do par
    /// chega como `ConnectInfo<SocketAddr>`, base de `TrustedProxies` e
    /// `IpPolicySet`.
    #[cfg(feature = "serve")]
    pub async fn serve(self, listener: tokio::net::TcpListener) -> std::io::Result<()> {
        axum::serve(
            listener,
            self.router
                .into_make_service_with_connect_info::<SocketAddr>(),
        )
        .await
    }
}

impl Service<Request> for App {
    type Response = Response;
    type Error = Infallible;
    type Future = <Router<()> as Service<Request>>::Future;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        <Router<()> as Service<Request>>::poll_ready(&mut self.router, cx)
    }

    fn call(&mut self, request: Request) -> Self::Future {
        <Router<()> as Service<Request>>::call(&mut self.router, request)
    }
}

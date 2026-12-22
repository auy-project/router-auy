#![allow(
    unreachable_pub,
    reason = "itens publicos reexportados por mod.rs; modulo e privado ao crate"
)]
use super::*;

/// Erro do corpo: o limite de eventos é nosso, não do handler.
pub type BodyError = Box<dyn std::error::Error + Send + Sync>;

/// Um frame do corpo ou o fim do stream.
pub type FrameResult = Poll<Option<Result<Frame<bytes::Bytes>, BodyError>>>;

/// Corpo que segura o permit do semáforo até o último frame e conta eventos.
///
/// Sem isso o limite de concorrência só vale até o handler devolver o head:
/// um stream lento continuaria sem limite, e `Budget::max_events` não passaria
/// de metadado. O erro do corpo é caixa porque o limite é nosso, não do handler.
pub struct PermitBody<B> {
    inner: B,
    _permit: OwnedSemaphorePermit,
    frames: u32,
    max_frames: u32,
}

impl<B> PermitBody<B> {
    pub const fn new(inner: B, permit: OwnedSemaphorePermit, max_frames: u32) -> Self {
        Self {
            inner,
            _permit: permit,
            frames: 0,
            max_frames,
        }
    }
}

impl<B> http_body::Body for PermitBody<B>
where
    B: http_body::Body<Data = bytes::Bytes> + Unpin,
    B::Error: Into<BodyError>,
{
    type Data = bytes::Bytes;
    type Error = BodyError;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let this = self.get_mut();
        match Pin::new(&mut this.inner).poll_frame(cx) {
            Poll::Ready(Some(Ok(frame))) => this.count_frame(frame),
            Poll::Ready(Some(Err(error))) => Poll::Ready(Some(Err(error.into()))),
            Poll::Ready(None) => Poll::Ready(None),
            Poll::Pending => Poll::Pending,
        }
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}

impl<B> PermitBody<B> {
    /// Conta o evento e encerra o stream quando o orçamento acaba.
    fn count_frame(&mut self, frame: Frame<bytes::Bytes>) -> FrameResult {
        self.frames = self.frames.saturating_add(1);
        if self.frames > self.max_frames {
            return Poll::Ready(Some(Err(std::io::Error::other(
                "limite de eventos excedido",
            )
            .into())));
        }
        Poll::Ready(Some(Ok(frame)))
    }
}

impl<S> FromRequestParts<S> for Grant
where
    S: Send + Sync,
{
    type Rejection = RouteError;

    fn from_request_parts(
        parts: &mut Parts,
        _state: &S,
    ) -> impl Future<Output = Result<Self, Self::Rejection>> {
        std::future::ready(
            parts
                .extensions
                .get::<Self>()
                .cloned()
                .ok_or(RouteError::Unauthenticated),
        )
    }
}

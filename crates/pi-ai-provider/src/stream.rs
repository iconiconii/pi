use std::pin::Pin;

use async_trait::async_trait;
use futures::Stream;
use pi_ai_types::stream::AiStreamEvent;

use crate::{ProviderError, ProviderRequest};

pub type ProviderEventStream =
    Pin<Box<dyn Stream<Item = Result<AiStreamEvent, ProviderError>> + Send + 'static>>;

#[async_trait]
pub trait ProviderClient: Send + Sync {
    async fn stream(&self, request: ProviderRequest) -> Result<ProviderEventStream, ProviderError>;
}

#[async_trait]
impl<T> ProviderClient for Box<T>
where
    T: ProviderClient + ?Sized,
{
    async fn stream(&self, request: ProviderRequest) -> Result<ProviderEventStream, ProviderError> {
        (**self).stream(request).await
    }
}

use crate::MessagingError;
use async_nats::jetstream;
use async_nats::jetstream::kv;
use async_trait::async_trait;
use facepay_proto::JetStreamStream;
use std::time::Duration;

/// Remembers values that may be used only once (request nonces).
#[async_trait]
pub trait NonceStore: Send + Sync + 'static {
    /// Records `key`. True the first time, false if it was already recorded.
    async fn claim(
        &self,
        key: &str,
    ) -> Result<bool, MessagingError>;
}

/// [`NonceStore`] on a JetStream key-value bucket whose entries expire on their own.
pub struct KvNonceStore {
    bucket: kv::Store,
}

impl std::fmt::Debug for KvNonceStore {
    fn fmt(
        &self,
        formatter: &mut std::fmt::Formatter<'_>,
    ) -> std::fmt::Result {
        formatter.write_str("KvNonceStore")
    }
}

impl KvNonceStore {
    /// Creates the bucket if needed; `ttl` should be a little over the timestamp window.
    pub async fn open(
        client: async_nats::Client,
        ttl: Duration,
    ) -> Result<Self, MessagingError> {
        let context = jetstream::new(client);
        let name = JetStreamStream::NONCE_BUCKET.to_owned();
        let bucket = match context.get_key_value(&name).await {
            Ok(existing) => existing,
            Err(_) => context
                .create_key_value(kv::Config {
                    bucket: name,
                    max_age: ttl,
                    history: 1,
                    ..kv::Config::default()
                })
                .await
                .map_err(|error| MessagingError::JetStream(error.to_string()))?,
        };

        Ok(Self { bucket })
    }
}

#[async_trait]
impl NonceStore for KvNonceStore {
    async fn claim(
        &self,
        key: &str,
    ) -> Result<bool, MessagingError> {
        match self.bucket.create(key, "1".into()).await {
            Ok(_) => Ok(true),
            Err(error) if error.kind() == kv::CreateErrorKind::AlreadyExists => Ok(false),
            Err(error) => Err(MessagingError::JetStream(error.to_string())),
        }
    }
}

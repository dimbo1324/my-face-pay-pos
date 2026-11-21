use crate::MessagingError;
use async_nats::jetstream;
use async_nats::jetstream::kv;
use std::time::Duration;

/// A JetStream key-value bucket that keeps one value per key and drops it after a lifetime.
pub(crate) struct ExpiringBucket;

impl ExpiringBucket {
    /// The bucket `name`, created with `ttl` when it is missing. An existing bucket keeps its
    /// settings: changing them is a deliberate operator step.
    pub(crate) async fn open(
        context: &jetstream::Context,
        name: &str,
        ttl: Duration,
    ) -> Result<kv::Store, MessagingError> {
        match context.get_key_value(name).await {
            Ok(existing) => Ok(existing),
            Err(_) => context
                .create_key_value(kv::Config {
                    bucket: name.to_owned(),
                    max_age: ttl,
                    history: 1,
                    ..kv::Config::default()
                })
                .await
                .map_err(MessagingError::jetstream),
        }
    }
}

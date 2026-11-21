#[derive(Debug, thiserror::Error)]
pub enum MessagingError {
    #[error("cannot connect to NATS at {url}: {reason}")]
    Connect { url: String, reason: String },

    #[error("request on {subject} failed: {reason}")]
    Request { subject: String, reason: String },

    #[error("publish on {subject} was not acknowledged within the timeout")]
    AckTimeout { subject: String },

    #[error("publish on {subject} was refused by JetStream: {reason}")]
    NotAcknowledged { subject: String, reason: String },

    #[error("invalid NATS connection options: {reason}")]
    Options { reason: String },

    #[error("nobody serves {subject}")]
    NoResponders { subject: String },

    #[error("message on {subject} is not valid protobuf: {reason}")]
    Decode { subject: String, reason: String },

    #[error("JetStream setup failed: {0}")]
    JetStream(String),
}

impl MessagingError {
    pub(crate) fn jetstream(error: impl std::fmt::Display) -> Self {
        Self::JetStream(error.to_string())
    }
}

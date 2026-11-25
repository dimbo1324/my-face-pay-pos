const SQLSTATE_INTEGRITY_CONSTRAINT_CLASS: &str = "23";

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Database(String),

    /// The database refused the row itself (a foreign key, a `NOT NULL` or a `CHECK`): the
    /// same row is refused on every attempt, so retrying it is pointless.
    #[error("database constraint violated: {0}")]
    Constraint(String),

    #[error("vector index error: {0}")]
    Index(String),

    #[error("storage security settings are invalid: {0}")]
    Configuration(String),

    #[error("{0} not found")]
    NotFound(&'static str),

    #[error("invalid input: {0}")]
    Invalid(&'static str),
}

impl StoreError {
    /// Whether retrying the very same operation can never succeed: the input or the row is
    /// what is wrong, not the database's mood.
    #[must_use]
    pub const fn is_permanent(&self) -> bool {
        matches!(self, Self::Constraint(_) | Self::Invalid(_))
    }

    /// Sorts a database error by its SQLSTATE: class 23 is an integrity violation, which
    /// repeats; anything else (a lost connection, a timeout, a deadlock) may not.
    pub(crate) fn classify(
        sqlstate: Option<&str>,
        message: String,
    ) -> Self {
        if sqlstate.is_some_and(|code| code.starts_with(SQLSTATE_INTEGRITY_CONSTRAINT_CLASS)) {
            Self::Constraint(message)
        } else {
            Self::Database(message)
        }
    }

    pub(crate) fn from_row_write(error: &sqlx::Error) -> Self {
        let sqlstate = error
            .as_database_error()
            .and_then(sqlx::error::DatabaseError::code);

        Self::classify(sqlstate.as_deref(), error.to_string())
    }
}

impl From<sqlx::Error> for StoreError {
    fn from(error: sqlx::Error) -> Self {
        Self::Database(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_integrity_violation_is_permanent_and_anything_else_may_pass() {
        for code in ["23503", "23502", "23514", "23505"] {
            assert!(
                StoreError::classify(Some(code), "x".to_owned()).is_permanent(),
                "{code}"
            );
        }

        for code in [Some("40001"), Some("57P01"), Some("08006"), None] {
            assert!(
                !StoreError::classify(code, "x".to_owned()).is_permanent(),
                "{code:?}"
            );
        }
    }

    #[test]
    fn invalid_input_is_permanent_and_a_missing_row_is_not_a_reason_to_stop() {
        assert!(StoreError::Invalid("event id").is_permanent());
        assert!(!StoreError::NotFound("user").is_permanent());
        assert!(!StoreError::Database("x".to_owned()).is_permanent());
    }
}

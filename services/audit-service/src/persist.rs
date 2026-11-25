//! What becomes of one audit event once the table has been asked to take it.
//!
//! A write that fails for a passing reason (a lost connection, a timeout) is tried again. A
//! write the database refuses because of the row itself (a reference to a tenant or terminal
//! that does not exist) would be refused every time, and redelivering it forever would hold
//! up every event behind it. Such an event is stored without the references the database does
//! not know, with those ids kept in its reason, so the trail still shows what happened.

use facepay_store::AuditRecord;
use facepay_store::AuditWrite;
use facepay_store::StoreError;
use std::future::Future;

const UNCONFIRMED_REFS_MARKER: &str = "UNCONFIRMED_REFS";

/// How the consumer answers the stream message after the write was tried.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Persisted {
    Stored,
    Duplicate,
    /// Stored without its references because the database knows none of them.
    StoredUnreferenced,
    /// Refused for good, even without references: the message is terminated, not redelivered.
    Refused(String),
    /// Refused for now: the message is redelivered later.
    Retry(String),
}

pub(crate) async fn persist<W, F>(
    record: AuditRecord,
    write: W,
) -> Persisted
where
    W: Fn(AuditRecord) -> F,
    F: Future<Output = Result<AuditWrite, StoreError>>,
{
    match write(record.clone()).await {
        Ok(AuditWrite::Stored) => Persisted::Stored,
        Ok(AuditWrite::Duplicate) => Persisted::Duplicate,
        Err(error) if error.is_permanent() => unreferenced(record, error, write).await,
        Err(error) => Persisted::Retry(error.to_string()),
    }
}

async fn unreferenced<W, F>(
    record: AuditRecord,
    refusal: StoreError,
    write: W,
) -> Persisted
where
    W: Fn(AuditRecord) -> F,
    F: Future<Output = Result<AuditWrite, StoreError>>,
{
    let Some(stripped) = without_references(&record) else {
        return Persisted::Refused(refusal.to_string());
    };

    match write(stripped).await {
        Ok(AuditWrite::Stored | AuditWrite::Duplicate) => Persisted::StoredUnreferenced,
        Err(error) if error.is_permanent() => Persisted::Refused(error.to_string()),
        Err(error) => Persisted::Retry(error.to_string()),
    }
}

/// The record with its four references cleared and their ids moved into the reason. `None`
/// when it had none, so clearing them cannot change the outcome.
fn without_references(record: &AuditRecord) -> Option<AuditRecord> {
    let references = [
        ("tenant", record.tenant_id),
        ("terminal", record.terminal_id),
        ("user", record.user_id),
        ("template", record.template_id),
    ];

    if references.iter().all(|(_, id)| id.is_none()) {
        return None;
    }

    let unconfirmed = references
        .iter()
        .filter_map(|(name, id)| id.map(|id| format!("{name}={id}")))
        .collect::<Vec<_>>()
        .join(" ");
    let reason = match record.reason.as_deref() {
        Some(reason) if !reason.is_empty() => {
            format!("{reason} {UNCONFIRMED_REFS_MARKER} {unconfirmed}")
        }
        _ => format!("{UNCONFIRMED_REFS_MARKER} {unconfirmed}"),
    };

    Some(AuditRecord {
        tenant_id: None,
        terminal_id: None,
        user_id: None,
        template_id: None,
        reason: Some(reason),
        ..record.clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use facepay_platform::testing::TestLogging;
    use std::sync::Mutex;
    use uuid::Uuid;

    fn record() -> AuditRecord {
        AuditRecord {
            event_id: "e1".to_owned(),
            request_id: Uuid::new_v4(),
            kind: "access_denied".to_owned(),
            tenant_id: Some(Uuid::new_v4()),
            terminal_id: Some(Uuid::new_v4()),
            reason: Some("ADMIN_TERMINAL_NOT_FOUND".to_owned()),
            ..AuditRecord::default()
        }
    }

    fn violation() -> StoreError {
        StoreError::Constraint("foreign key".to_owned())
    }

    #[tokio::test]
    async fn a_row_the_table_takes_is_stored() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let persisted = persist(record(), |_| async { Ok(AuditWrite::Stored) }).await;

        assert_eq!(persisted, Persisted::Stored);
    }

    #[tokio::test]
    async fn an_event_stored_before_is_a_duplicate() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let persisted = persist(record(), |_| async { Ok(AuditWrite::Duplicate) }).await;

        assert_eq!(persisted, Persisted::Duplicate);
    }

    #[tokio::test]
    async fn a_passing_failure_is_retried_not_stripped() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let attempts = Mutex::new(0_u32);
        let counted = &attempts;
        let persisted = persist(record(), |_| async move {
            *counted.lock().unwrap() += 1;

            Err(StoreError::Database("connection reset".to_owned()))
        })
        .await;

        assert!(matches!(persisted, Persisted::Retry(_)), "{persisted:?}");
        assert_eq!(*attempts.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn an_event_that_names_unknown_ids_is_stored_without_them_and_keeps_them_in_its_reason() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let user = Uuid::new_v4();
        let template = Uuid::new_v4();
        let original = AuditRecord {
            user_id: Some(user),
            template_id: Some(template),
            ..record()
        };
        let tenant = original.tenant_id.unwrap();
        let terminal = original.terminal_id.unwrap();
        let written = Mutex::new(Vec::new());
        let log = &written;
        let persisted = persist(original, |attempt: AuditRecord| async move {
            log.lock().unwrap().push(attempt.clone());

            if attempt.tenant_id.is_some()
                || attempt.terminal_id.is_some()
                || attempt.user_id.is_some()
                || attempt.template_id.is_some()
            {
                Err(violation())
            } else {
                Ok(AuditWrite::Stored)
            }
        })
        .await;
        let written = written.lock().unwrap();
        let stored = written.last().unwrap();

        assert_eq!(persisted, Persisted::StoredUnreferenced);
        assert_eq!(written.len(), 2);
        assert!(stored.tenant_id.is_none());
        assert!(stored.terminal_id.is_none());
        assert!(stored.user_id.is_none());
        assert!(stored.template_id.is_none());

        let reason = stored.reason.as_deref().unwrap();

        assert!(reason.starts_with("ADMIN_TERMINAL_NOT_FOUND UNCONFIRMED_REFS"));
        assert!(reason.contains(&format!("tenant={tenant}")));
        assert!(reason.contains(&format!("terminal={terminal}")));
        assert!(reason.contains(&format!("user={user}")));
        assert!(reason.contains(&format!("template={template}")));
        assert_eq!(stored.event_id, "e1", "the event id decides deduplication");
    }

    #[tokio::test]
    async fn stripping_references_without_a_prior_reason_starts_with_unconfirmed_refs() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        for prior in [None, Some(String::new())] {
            let original = AuditRecord {
                reason: prior,
                ..record()
            };
            let tenant = original.tenant_id.unwrap();
            let written = Mutex::new(Vec::new());
            let log = &written;
            let persisted = persist(original, |attempt: AuditRecord| async move {
                log.lock().unwrap().push(attempt.clone());

                if attempt.tenant_id.is_some() {
                    Err(violation())
                } else {
                    Ok(AuditWrite::Stored)
                }
            })
            .await;

            assert_eq!(persisted, Persisted::StoredUnreferenced);

            let binding = written.lock().unwrap();
            let reason = binding.last().unwrap().reason.as_deref().unwrap();

            assert!(reason.starts_with("UNCONFIRMED_REFS "), "{reason:?}");
            assert!(reason.contains(&format!("tenant={tenant}")), "{reason:?}");
        }
    }

    #[tokio::test]
    async fn a_duplicate_on_the_stripped_write_counts_as_stored_unreferenced() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let persisted = persist(record(), |attempt: AuditRecord| async move {
            if attempt.tenant_id.is_some() {
                Err(violation())
            } else {
                Ok(AuditWrite::Duplicate)
            }
        })
        .await;

        assert_eq!(persisted, Persisted::StoredUnreferenced);
    }

    #[tokio::test]
    async fn a_row_refused_without_references_is_refused_for_good() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let attempts = Mutex::new(0_u32);
        let counted = &attempts;
        let persisted = persist(record(), |_| async move {
            *counted.lock().unwrap() += 1;

            Err(violation())
        })
        .await;

        assert!(matches!(persisted, Persisted::Refused(_)), "{persisted:?}");
        assert_eq!(*attempts.lock().unwrap(), 2);
    }

    #[tokio::test]
    async fn an_event_with_no_references_that_is_refused_is_not_retried_in_a_loop() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let attempts = Mutex::new(0_u32);
        let bare = AuditRecord {
            tenant_id: None,
            terminal_id: None,
            ..record()
        };
        let counted = &attempts;
        let persisted = persist(bare, |_| async move {
            *counted.lock().unwrap() += 1;

            Err(StoreError::Invalid("event id"))
        })
        .await;

        assert!(matches!(persisted, Persisted::Refused(_)), "{persisted:?}");
        assert_eq!(*attempts.lock().unwrap(), 1);
    }

    #[tokio::test]
    async fn a_passing_failure_while_storing_the_stripped_row_is_retried() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let persisted = persist(record(), |attempt: AuditRecord| async move {
            if attempt.tenant_id.is_some() {
                Err(violation())
            } else {
                Err(StoreError::Database("timeout".to_owned()))
            }
        })
        .await;

        assert!(matches!(persisted, Persisted::Retry(_)), "{persisted:?}");
    }
}

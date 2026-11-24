use crate::InMemoryDirectory;
use crate::NewTerminal;
use crate::StatusChange;
use crate::StoreError;
use crate::TERMINAL_LIST_LIMIT;
use crate::TerminalAdmin;
use crate::TerminalAdminError;
use crate::TerminalEntry;
use crate::TerminalStatus;
use async_trait::async_trait;
use uuid::Uuid;

#[async_trait]
impl TerminalAdmin for InMemoryDirectory {
    async fn register(
        &self,
        terminal: &NewTerminal,
    ) -> Result<TerminalEntry, TerminalAdminError> {
        let mut state = self.lock_state()?;

        if !state.tenants.contains_key(&terminal.tenant_id()) {
            return Err(TerminalAdminError::UnknownTenant);
        }

        if state
            .terminals
            .values()
            .any(|stored| stored.certificate_fingerprint == terminal.certificate_fingerprint())
        {
            return Err(TerminalAdminError::DuplicateFingerprint);
        }

        let registered = TerminalEntry {
            id: Uuid::new_v4(),
            tenant_id: terminal.tenant_id(),
            name: terminal.name().to_owned(),
            certificate_fingerprint: terminal.certificate_fingerprint().to_owned(),
            status: TerminalStatus::Active,
            can_enroll: terminal.can_enroll(),
            created_at_unix: 0,
        };

        state.terminals.insert(registered.id, registered.clone());

        Ok(registered)
    }

    async fn list(
        &self,
        tenant_id: Uuid,
    ) -> Result<Vec<TerminalEntry>, StoreError> {
        let state = self.lock_state()?;
        let mut found: Vec<TerminalEntry> = state
            .terminals
            .values()
            .filter(|stored| stored.tenant_id == tenant_id)
            .cloned()
            .collect();

        found.sort_by_key(|stored| (stored.created_at_unix, stored.id));
        found.truncate(usize::try_from(TERMINAL_LIST_LIMIT).unwrap_or(usize::MAX));

        Ok(found)
    }

    async fn find(
        &self,
        tenant_id: Uuid,
        terminal_id: Uuid,
    ) -> Result<Option<TerminalEntry>, StoreError> {
        Ok(self
            .lock_state()?
            .terminals
            .get(&terminal_id)
            .filter(|stored| stored.tenant_id == tenant_id)
            .cloned())
    }

    async fn change_status(
        &self,
        tenant_id: Uuid,
        terminal_id: Uuid,
        change: StatusChange,
    ) -> Result<TerminalEntry, TerminalAdminError> {
        let mut state = self.lock_state()?;
        let stored = state
            .terminals
            .get_mut(&terminal_id)
            .filter(|stored| stored.tenant_id == tenant_id)
            .ok_or(TerminalAdminError::NotFound)?;

        if !change.sources().contains(&stored.status) {
            return Err(TerminalAdminError::InvalidTransition {
                from: stored.status.as_str(),
                change: change.name(),
            });
        }

        stored.status = change.target();

        Ok(stored.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Directory;
    use facepay_platform::testing::TestLogging;

    fn fp(ch: char) -> String {
        std::iter::repeat_n(ch, 64).collect()
    }

    #[tokio::test]
    async fn register_rejects_unknown_tenant_and_duplicate_fingerprint() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let directory = InMemoryDirectory::new();
        let tenant_a = directory.add_tenant(true);
        let tenant_b = directory.add_tenant(true);
        let unknown = NewTerminal::new(Uuid::new_v4(), "till-0", &fp('a'), false).unwrap();

        assert!(matches!(
            directory.register(&unknown).await,
            Err(TerminalAdminError::UnknownTenant)
        ));

        let first = NewTerminal::new(tenant_a, "till-1", &fp('a'), true).unwrap();
        let registered = directory.register(&first).await.unwrap();

        assert_eq!(registered.status, TerminalStatus::Active);
        assert!(registered.can_enroll);

        let dup_same = NewTerminal::new(tenant_a, "till-2", &fp('a'), false).unwrap();
        let dup_other = NewTerminal::new(tenant_b, "till-3", &fp('a'), false).unwrap();

        assert!(matches!(
            directory.register(&dup_same).await,
            Err(TerminalAdminError::DuplicateFingerprint)
        ));
        assert!(matches!(
            directory.register(&dup_other).await,
            Err(TerminalAdminError::DuplicateFingerprint)
        ));
    }

    #[tokio::test]
    async fn blocking_and_unblocking_toggle_lookup_and_reject_invalid_steps() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let directory = InMemoryDirectory::new();
        let tenant = directory.add_tenant(true);
        let fingerprint = fp('b');
        let entry = directory
            .register(&NewTerminal::new(tenant, "till-1", &fingerprint, false).unwrap())
            .await
            .unwrap();

        assert!(
            directory
                .terminal_by_fingerprint(&fingerprint)
                .await
                .unwrap()
                .is_some()
        );
        assert!(matches!(
            directory
                .change_status(tenant, entry.id, StatusChange::Unblock)
                .await,
            Err(TerminalAdminError::InvalidTransition {
                from: "active",
                change: "unblock",
            })
        ));

        let blocked = directory
            .change_status(tenant, entry.id, StatusChange::Block)
            .await
            .unwrap();

        assert_eq!(blocked.status, TerminalStatus::Suspended);
        assert!(
            directory
                .terminal_by_fingerprint(&fingerprint)
                .await
                .unwrap()
                .is_none()
        );
        assert!(matches!(
            directory
                .change_status(tenant, entry.id, StatusChange::Block)
                .await,
            Err(TerminalAdminError::InvalidTransition {
                from: "suspended",
                change: "block",
            })
        ));

        let unblocked = directory
            .change_status(tenant, entry.id, StatusChange::Unblock)
            .await
            .unwrap();

        assert_eq!(unblocked.status, TerminalStatus::Active);
        assert!(
            directory
                .terminal_by_fingerprint(&fingerprint)
                .await
                .unwrap()
                .is_some()
        );
    }

    #[tokio::test]
    async fn revoking_a_terminal_is_permanent_from_active_or_suspended() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let directory = InMemoryDirectory::new();
        let tenant = directory.add_tenant(true);
        let fp_active = fp('c');
        let fp_suspended = fp('d');
        let first = directory
            .register(&NewTerminal::new(tenant, "till-1", &fp_active, false).unwrap())
            .await
            .unwrap();
        let second = directory
            .register(&NewTerminal::new(tenant, "till-2", &fp_suspended, false).unwrap())
            .await
            .unwrap();

        directory
            .change_status(tenant, second.id, StatusChange::Block)
            .await
            .unwrap();

        for (id, fingerprint) in [(first.id, fp_active), (second.id, fp_suspended)] {
            let revoked = directory
                .change_status(tenant, id, StatusChange::Revoke)
                .await
                .unwrap();

            assert_eq!(revoked.status, TerminalStatus::Revoked);
            assert!(
                directory
                    .terminal_by_fingerprint(&fingerprint)
                    .await
                    .unwrap()
                    .is_none()
            );

            for change in [
                StatusChange::Block,
                StatusChange::Unblock,
                StatusChange::Revoke,
            ] {
                assert!(matches!(
                    directory.change_status(tenant, id, change).await,
                    Err(TerminalAdminError::InvalidTransition {
                        from: "revoked",
                        ..
                    })
                ));
            }
        }
    }

    #[tokio::test]
    async fn terminal_admin_operations_are_isolated_per_tenant() {
        TestLogging::install(env!("CARGO_CRATE_NAME"));

        let directory = InMemoryDirectory::new();
        let tenant_a = directory.add_tenant(true);
        let tenant_b = directory.add_tenant(true);
        let term_a = directory
            .register(&NewTerminal::new(tenant_a, "till-a", &fp('1'), false).unwrap())
            .await
            .unwrap();
        let term_b = directory
            .register(&NewTerminal::new(tenant_b, "till-b", &fp('2'), false).unwrap())
            .await
            .unwrap();

        assert_eq!(
            directory.list(tenant_a).await.unwrap(),
            vec![term_a.clone()]
        );
        assert_eq!(
            directory.list(tenant_b).await.unwrap(),
            vec![term_b.clone()]
        );
        assert_eq!(directory.find(tenant_b, term_a.id).await.unwrap(), None);
        assert!(matches!(
            directory
                .change_status(tenant_b, term_a.id, StatusChange::Block)
                .await,
            Err(TerminalAdminError::NotFound)
        ));
        assert_eq!(
            directory
                .find(tenant_a, term_a.id)
                .await
                .unwrap()
                .unwrap()
                .status,
            TerminalStatus::Active
        );
    }
}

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

use super::Server;
use super::denied;
use super::password;
use super::seed;
use super::tenant_connection;
use facepay_platform::testing::TestLogging;
use facepay_store::Directory;
use facepay_store::NewTerminal;
use facepay_store::PostgresDirectory;
use facepay_store::StatusChange;
use facepay_store::TerminalAdmin;
use facepay_store::TerminalAdminError;
use facepay_store::TerminalStatus;
use sqlx::Row;
use uuid::Uuid;

#[tokio::test]
async fn terminal_administration_runs_under_the_gateway_role_and_the_guards_hold() {
    TestLogging::install("facepay-e2e-secure-postgres");

    let server = Server::start(true).await;
    let migrator = server
        .pool("facepay_migrator", &password("facepay_migrator"))
        .await;

    sqlx::migrate!("../../db/migrations")
        .run(&migrator)
        .await
        .expect("the owner role applies every migration");

    let (tenant, seeded) = seed(&migrator).await;
    let other_tenant: Uuid =
        sqlx::query("INSERT INTO tenants (name) VALUES ('Other') RETURNING id")
            .fetch_one(&migrator)
            .await
            .unwrap()
            .get("id");
    let gateway_pool = server
        .pool("facepay_gateway", &password("facepay_gateway"))
        .await;
    let gateway = PostgresDirectory::from_pool(gateway_pool.clone());
    let fingerprint = "b".repeat(64);
    let new = NewTerminal::new(tenant, "till 2", &fingerprint, true).unwrap();

    let registered = gateway.register(&new).await.unwrap();

    assert_eq!(registered.status, TerminalStatus::Active);
    assert!(registered.can_enroll);
    assert_eq!(registered.certificate_fingerprint, fingerprint);
    assert!(registered.created_at_unix > 0);
    assert!(matches!(
        gateway.register(&new).await,
        Err(TerminalAdminError::DuplicateFingerprint)
    ));
    assert!(matches!(
        gateway
            .register(&NewTerminal::new(Uuid::new_v4(), "x", &"c".repeat(64), false).unwrap())
            .await,
        Err(TerminalAdminError::UnknownTenant)
    ));
    assert_eq!(gateway.list(tenant).await.unwrap().len(), 2);
    assert_eq!(gateway.list(other_tenant).await.unwrap().len(), 0);
    assert!(
        gateway
            .find(other_tenant, registered.id)
            .await
            .unwrap()
            .is_none(),
        "another tenant cannot see the terminal"
    );
    assert!(matches!(
        gateway
            .change_status(other_tenant, registered.id, StatusChange::Block)
            .await,
        Err(TerminalAdminError::NotFound)
    ));
    assert!(
        gateway
            .terminal_by_fingerprint(&fingerprint)
            .await
            .unwrap()
            .is_some()
    );

    let blocked = gateway
        .change_status(tenant, registered.id, StatusChange::Block)
        .await
        .unwrap();

    assert_eq!(blocked.status, TerminalStatus::Suspended);
    assert!(
        gateway
            .terminal_by_fingerprint(&fingerprint)
            .await
            .unwrap()
            .is_none(),
        "a blocked terminal is not found by the very next lookup"
    );
    assert!(matches!(
        gateway
            .change_status(tenant, registered.id, StatusChange::Block)
            .await,
        Err(TerminalAdminError::InvalidTransition { .. })
    ));

    gateway
        .change_status(tenant, registered.id, StatusChange::Unblock)
        .await
        .unwrap();

    assert!(
        gateway
            .terminal_by_fingerprint(&fingerprint)
            .await
            .unwrap()
            .is_some()
    );

    let revoked = gateway
        .change_status(tenant, registered.id, StatusChange::Revoke)
        .await
        .unwrap();

    assert_eq!(revoked.status, TerminalStatus::Revoked);
    assert!(
        gateway
            .terminal_by_fingerprint(&fingerprint)
            .await
            .unwrap()
            .is_none()
    );

    for change in [
        StatusChange::Unblock,
        StatusChange::Block,
        StatusChange::Revoke,
    ] {
        assert!(
            matches!(
                gateway.change_status(tenant, registered.id, change).await,
                Err(TerminalAdminError::InvalidTransition {
                    from: "revoked",
                    ..
                })
            ),
            "a revoked terminal accepts no change"
        );
    }

    // The gateway role holds exactly the columns the admin API needs.
    for statement in [
        "UPDATE terminals SET name = 'renamed'",
        "UPDATE terminals SET can_enroll = NOT can_enroll",
        "UPDATE terminals SET tenant_id = tenant_id",
        "UPDATE terminals SET certificate_fingerprint = certificate_fingerprint",
        "UPDATE terminals SET last_seen_at = now()",
        "DELETE FROM terminals",
        "SELECT last_seen_at FROM terminals",
    ] {
        assert!(
            denied(sqlx::query(statement).execute(&gateway_pool).await),
            "the gateway role must not run: {statement}"
        );
    }

    assert!(denied(
        sqlx::query(
            "INSERT INTO terminals (tenant_id, name, certificate_fingerprint, status) \
             VALUES ($1, 'sneaky', $2, 'revoked')"
        )
        .bind(tenant)
        .bind("d".repeat(64))
        .execute(&gateway_pool)
        .await
    ));

    // The other service roles gain nothing on terminals.
    for (user, role) in [
        ("facepay_identity", "identity"),
        ("facepay_audit", "audit"),
        ("facepay_payments", "payments"),
    ] {
        let pool = server.pool(user, &password(user)).await;

        for statement in [
            "UPDATE terminals SET status = 'suspended'",
            "DELETE FROM terminals",
        ] {
            assert!(
                denied(sqlx::query(statement).execute(&pool).await),
                "{role} must not run: {statement}"
            );
        }

        assert!(
            denied(
                sqlx::query(
                    "INSERT INTO terminals (tenant_id, name, certificate_fingerprint) \
                     VALUES ($1, 'x', $2)"
                )
                .bind(tenant)
                .bind("e".repeat(64))
                .execute(&pool)
                .await
            ),
            "{role} must not insert terminals"
        );
    }

    // The triggers bind the table owner as well.
    let mut owner = tenant_connection(&migrator, tenant).await;
    let mut refusal = async |statement: &'static str, id: Uuid| -> String {
        sqlx::query(statement)
            .bind(id)
            .execute(&mut owner)
            .await
            .expect_err("the trigger refuses")
            .to_string()
    };

    assert!(
        refusal(
            "UPDATE terminals SET status = 'active' WHERE id = $1",
            registered.id
        )
        .await
        .contains("revoked terminal can never be changed")
    );
    assert!(
        refusal(
            "UPDATE terminals SET name = 'again' WHERE id = $1",
            registered.id
        )
        .await
        .contains("revoked terminal can never be changed")
    );
    assert!(
        refusal("DELETE FROM terminals WHERE id = $1", seeded)
            .await
            .contains("never deleted")
    );
    assert!(
        refusal(
            "UPDATE terminals SET tenant_id = (SELECT id FROM tenants WHERE name = 'Other') WHERE id = $1",
            seeded
        )
        .await
        .contains("identity of a terminal is immutable")
    );
    assert!(
        refusal(
            "UPDATE terminals SET certificate_fingerprint = repeat('f', 64) WHERE id = $1",
            seeded
        )
        .await
        .contains("identity of a terminal is immutable")
    );
}

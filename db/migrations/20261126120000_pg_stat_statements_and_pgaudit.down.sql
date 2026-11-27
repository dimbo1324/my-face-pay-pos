-- Only a superuser can drop the extensions; in the secure profile they belong to the bootstrap.

DO $$
BEGIN
    IF (SELECT rolsuper FROM pg_roles WHERE rolname = current_user) THEN
        DROP EXTENSION IF EXISTS pgaudit;
        DROP EXTENSION IF EXISTS pg_stat_statements;
    END IF;
END;
$$;

-- Least-privilege database roles (SECURITY.md S19). Run ONCE as the Lightsail master user, after the
-- first deploy has created the schema. Replace the two passwords. Then set in the server .env:
--   MIGRATE_DATABASE_URL=postgres://southstar_owner:<pw>@<host>:5432/postgres?sslmode=verify-full&sslrootcert=/etc/ssl/rds-ca.pem
--   DATABASE_URL=postgres://southstar_app:<pw>@<host>:5432/postgres?sslmode=verify-full&sslrootcert=/etc/ssl/rds-ca.pem
-- The api runs migrations as the owner and everything else as the app role, which can read and write
-- rows but cannot ALTER/DROP/TRUNCATE, disable triggers, or rewrite the audit log / ledger.

CREATE ROLE southstar_owner LOGIN PASSWORD 'CHANGE-ME-owner';
CREATE ROLE southstar_app   LOGIN PASSWORD 'CHANGE-ME-app';

-- Schema + every existing object moves to the owner role (replace `dbmasteruser` with your master user).
GRANT southstar_owner TO dbmasteruser;
ALTER SCHEMA public OWNER TO southstar_owner;
REASSIGN OWNED BY dbmasteruser TO southstar_owner;

-- App role: rows only.
REVOKE CREATE ON SCHEMA public FROM PUBLIC;
GRANT CONNECT ON DATABASE postgres TO southstar_app;  -- the database in DATABASE_URL
GRANT USAGE ON SCHEMA public TO southstar_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON ALL TABLES IN SCHEMA public TO southstar_app;
GRANT USAGE, SELECT, UPDATE ON ALL SEQUENCES IN SCHEMA public TO southstar_app;
-- Tables/sequences created by future migrations get the same grants automatically.
ALTER DEFAULT PRIVILEGES FOR ROLE southstar_owner IN SCHEMA public
  GRANT SELECT, INSERT, UPDATE, DELETE ON TABLES TO southstar_app;
ALTER DEFAULT PRIVILEGES FOR ROLE southstar_owner IN SCHEMA public
  GRANT USAGE, SELECT, UPDATE ON SEQUENCES TO southstar_app;

-- Append-only, enforced by privileges as well as the triggers (the app never updates/deletes these).
REVOKE UPDATE, DELETE ON audit_log, ledger_entries FROM southstar_app;

-- Sanity check (as southstar_app) — both must fail:
--   TRUNCATE audit_log;   ALTER TABLE audit_log DISABLE TRIGGER ALL;

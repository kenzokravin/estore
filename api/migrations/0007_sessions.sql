-- Session lifetimes + force sign-out (SECURITY.md S21, S22).
-- Admin sessions roll for `admin_session_days` (default 30); sensitive actions need a TOTP code from
-- the last 12 h (step-up). Customer sessions roll for 180 days with token rotation. Each account has
-- a session_epoch: a session is only valid while its epoch matches (bump = instant sign-out).
-- IPs are kept only as a /24 (IPv4) or /48 (IPv6) network for the session list (S20).

ALTER TABLE admins ADD COLUMN session_epoch INT NOT NULL DEFAULT 0;
ALTER TABLE customers ADD COLUMN session_epoch INT NOT NULL DEFAULT 0;

ALTER TABLE admin_sessions ADD COLUMN epoch INT NOT NULL DEFAULT 0;
ALTER TABLE admin_sessions ADD COLUMN mfa_at TIMESTAMPTZ;            -- last TOTP verified on this session
ALTER TABLE admin_sessions ADD COLUMN user_agent TEXT;
ALTER TABLE admin_sessions ADD COLUMN ip_net CIDR;
CREATE INDEX admin_sessions_seen_idx ON admin_sessions(admin_id, last_seen_at DESC);

ALTER TABLE customer_sessions ADD COLUMN epoch INT NOT NULL DEFAULT 0;
ALTER TABLE customer_sessions ADD COLUMN last_seen_at TIMESTAMPTZ NOT NULL DEFAULT now();
ALTER TABLE customer_sessions ADD COLUMN last_auth_at TIMESTAMPTZ NOT NULL DEFAULT now(); -- password / magic link
ALTER TABLE customer_sessions ADD COLUMN rotated_at TIMESTAMPTZ NOT NULL DEFAULT now();
ALTER TABLE customer_sessions ADD COLUMN prev_token_hash TEXT;               -- previous token, valid briefly after rotation
ALTER TABLE customer_sessions ADD COLUMN prev_valid_until TIMESTAMPTZ;
ALTER TABLE customer_sessions ADD COLUMN user_agent TEXT;
ALTER TABLE customer_sessions ADD COLUMN ip_net CIDR;
CREATE UNIQUE INDEX customer_sessions_prev_idx ON customer_sessions(prev_token_hash) WHERE prev_token_hash IS NOT NULL;
CREATE INDEX customer_sessions_seen_idx ON customer_sessions(customer_id, last_seen_at DESC);

INSERT INTO settings (key, value) VALUES ('sessions', '{"admin_session_days": 30, "admin_idle_minutes": null}')
ON CONFLICT (key) DO NOTHING;

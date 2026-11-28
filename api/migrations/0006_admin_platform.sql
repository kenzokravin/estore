-- Admin platform (PLAN 19a, FINANCE 28–34): two roles, admin users + invites, dashboard To-Do
-- dismissals, affiliate socials, indexes for the To-Do sources.

-- ── roles: owner → superadmin; editor/fulfilment/finance → admin ─────────────
ALTER TABLE admins DROP CONSTRAINT admins_role_check;
UPDATE admins SET role = CASE WHEN role = 'owner' THEN 'superadmin' ELSE 'admin' END;
ALTER TABLE admins ALTER COLUMN role SET DEFAULT 'admin';
ALTER TABLE admins ADD CONSTRAINT admins_role_check CHECK (role IN ('superadmin', 'admin'));

-- ── admin users ──────────────────────────────────────────────
-- Invited admins have no password until they accept (password_hash NULL can never verify).
ALTER TABLE admins ALTER COLUMN password_hash DROP NOT NULL;
ALTER TABLE admins ADD COLUMN name TEXT;
ALTER TABLE admins ADD COLUMN status TEXT NOT NULL DEFAULT 'active'
    CHECK (status IN ('invited', 'active', 'deactivated'));
ALTER TABLE admins ADD COLUMN last_login_at TIMESTAMPTZ;
ALTER TABLE admins ADD COLUMN invited_by UUID REFERENCES admins(id) ON DELETE SET NULL;
ALTER TABLE admins ADD COLUMN deactivated_at TIMESTAMPTZ;
CREATE INDEX admins_role_status_idx ON admins(role, status);
CREATE INDEX admins_invited_by_idx ON admins(invited_by);

-- One-time set-password links (48 h). Only the SHA-256 of the token is stored (S5).
CREATE TABLE admin_invites (
    token_hash TEXT PRIMARY KEY,
    admin_id   UUID NOT NULL REFERENCES admins(id) ON DELETE CASCADE,
    created_by UUID REFERENCES admins(id) ON DELETE SET NULL,
    expires_at TIMESTAMPTZ NOT NULL,
    used_at    TIMESTAMPTZ,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX admin_invites_admin_idx ON admin_invites(admin_id, created_at DESC);
CREATE INDEX admin_invites_expires_idx ON admin_invites(expires_at);
CREATE INDEX admin_invites_created_by_idx ON admin_invites(created_by);

-- ── dashboard To-Do (FINANCE 33) ─────────────────────────────
-- Items are computed live; this only records Done / Snooze. Team-wide: one person clearing an item
-- clears it for everyone (admin_id = who did it). Fingerprint = source:entity:urgency, so a worse
-- urgency (or a new entity) is a new fingerprint and resurfaces.
CREATE TABLE todo_dismissals (
    fingerprint TEXT PRIMARY KEY CHECK (length(fingerprint) <= 200),
    admin_id    UUID REFERENCES admins(id) ON DELETE SET NULL,
    action      TEXT NOT NULL CHECK (action IN ('dismiss', 'snooze')),
    until       TIMESTAMPTZ,
    at          TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX todo_dismissals_admin_idx ON todo_dismissals(admin_id);

-- To-Do source filters (SECURITY.md DB rule 2).
CREATE INDEX contact_messages_open_idx ON contact_messages(created_at) WHERE NOT handled;
CREATE INDEX purchase_orders_open_idx ON purchase_orders(expected_at) WHERE status IN ('ordered', 'partial');
CREATE INDEX orgs_pending_idx ON orgs(created_at) WHERE status = 'pending';
CREATE INDEX affiliates_pending_idx ON affiliates(created_at) WHERE status = 'pending';
CREATE INDEX affiliate_commissions_payable_now_idx ON affiliate_commissions(payable_at) WHERE status = 'payable';
CREATE INDEX variants_low_stock_idx ON variants(product_id) WHERE stock <= low_stock_threshold;
CREATE INDEX posts_draft_dated_idx ON posts(published_at) WHERE status = 'draft' AND published_at IS NOT NULL;
CREATE INDEX orders_risk_idx ON orders(created_at) WHERE radar_risk_level = 'highest';
CREATE INDEX payouts_created_idx ON payouts(created);

-- ── affiliate socials (FINANCE 30) ───────────────────────────
-- socials = {instagram, tiktok, youtube, facebook, x, website: https URL, followers?: {platform: n}}.
-- Application answers (audience, message) move to their own column.
ALTER TABLE affiliates ADD COLUMN application JSONB NOT NULL DEFAULT '{}';
UPDATE affiliates SET
    application = jsonb_strip_nulls(jsonb_build_object('audience', socials->>'audience', 'message', socials->>'message',
                                                       'platform', socials->>'platform', 'handle', socials->>'handle')),
    socials = CASE
        WHEN coalesce(socials->>'handle', '') = '' THEN '{}'::jsonb
        WHEN socials->>'platform' IN ('instagram', 'tiktok', 'youtube', 'facebook', 'x') AND socials->>'handle' ~* '^https://' THEN
            jsonb_build_object(socials->>'platform', socials->>'handle')
        WHEN socials->>'platform' = 'instagram' THEN jsonb_build_object('instagram', 'https://instagram.com/' || ltrim(socials->>'handle', '@'))
        WHEN socials->>'platform' = 'tiktok' THEN jsonb_build_object('tiktok', 'https://tiktok.com/@' || ltrim(socials->>'handle', '@'))
        WHEN socials->>'platform' = 'youtube' THEN jsonb_build_object('youtube', 'https://youtube.com/@' || ltrim(socials->>'handle', '@'))
        WHEN socials->>'platform' = 'facebook' THEN jsonb_build_object('facebook', 'https://facebook.com/' || ltrim(socials->>'handle', '@'))
        WHEN socials->>'handle' ~* '^https://' THEN jsonb_build_object('website', socials->>'handle')
        ELSE '{}'::jsonb
    END
WHERE socials ? 'platform' OR socials ? 'handle' OR socials ? 'audience' OR socials ? 'message';

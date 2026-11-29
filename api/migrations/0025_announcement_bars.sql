-- Announcement bars (PLAN 68): thin strips above the storefront header, managed in admin
-- (Sales & Marketing → Banners). Shown stacked in `position` order; optional link; background colour
-- picked in admin (text colour is derived for contrast); `animate` = continuous left→right scroll.
CREATE TABLE announcement_bars (
    id         UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    message    TEXT NOT NULL CHECK (char_length(message) BETWEEN 1 AND 160),
    link       TEXT CHECK (link IS NULL OR char_length(link) BETWEEN 1 AND 500),
    bg         TEXT NOT NULL DEFAULT '#0A0A0A' CHECK (bg ~ '^#[0-9A-Fa-f]{6}$'),
    animate    BOOLEAN NOT NULL DEFAULT false,
    active     BOOLEAN NOT NULL DEFAULT true,
    position   INT NOT NULL DEFAULT 0,
    updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
);
CREATE INDEX announcement_bars_active_position ON announcement_bars (position) WHERE active;

-- Journal archive (PLAN 61): posts get a third status `archived`.
-- Archived posts keep their URL (200, indexable) and stay in the archive / month / tag pages + sitemap,
-- but leave the main journal list, home latest, RSS and "Keep Reading".
ALTER TABLE posts DROP CONSTRAINT posts_status_check;
ALTER TABLE posts ADD CONSTRAINT posts_status_check CHECK (status IN ('draft', 'published', 'archived'));

-- Archive / month / tag listings read "published or archived, published_at <= now" ordered by date;
-- month pages range-scan published_at between Sydney month bounds.
CREATE INDEX posts_visible_published_idx ON posts (published_at DESC)
    WHERE status IN ('published', 'archived') AND published_at IS NOT NULL;

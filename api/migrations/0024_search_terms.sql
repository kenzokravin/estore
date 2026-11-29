-- Trending searches (PLAN 64): one row per (Sydney day, normalised term), only for searches that
-- returned results, so junk/offensive terms can't trend. Pruned after 90 days with other analytics.
CREATE TABLE search_terms_daily (
    day  DATE NOT NULL,
    term TEXT NOT NULL CHECK (char_length(term) BETWEEN 2 AND 40),
    n    INT  NOT NULL DEFAULT 1,
    PRIMARY KEY (day, term)
);

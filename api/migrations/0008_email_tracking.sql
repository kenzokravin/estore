-- Newsletter tracking + subscriber stats (FINANCE 60). Per-recipient send ids carry HMAC-signed
-- tokens for click/open/unsubscribe attribution. Clicks only redirect to links stored on the campaign
-- at send time (by index — no open redirect). IPs kept as /24 · /48 networks only (S20).

ALTER TABLE campaign_sends ADD COLUMN id UUID NOT NULL DEFAULT gen_random_uuid();
ALTER TABLE campaign_sends ADD CONSTRAINT campaign_sends_id_key UNIQUE (id);
ALTER TABLE campaign_sends ADD COLUMN open_count INT NOT NULL DEFAULT 0;
ALTER TABLE campaign_sends ADD COLUMN open_proxy BOOLEAN;                  -- first open looked like Apple MPP / image proxy
ALTER TABLE campaign_sends ADD COLUMN click_count INT NOT NULL DEFAULT 0;   -- human clicks only
ALTER TABLE campaign_sends ADD COLUMN bounced_at TIMESTAMPTZ;
ALTER TABLE campaign_sends ADD COLUMN complained_at TIMESTAMPTZ;
ALTER TABLE campaign_sends ADD COLUMN unsubscribed_at TIMESTAMPTZ;
CREATE INDEX campaign_sends_subscriber_idx ON campaign_sends(subscriber_id, sent_at DESC);
CREATE INDEX campaign_sends_sent_idx ON campaign_sends(sent_at);

-- Tracked links in body order, frozen when the campaign is sent.
ALTER TABLE campaigns ADD COLUMN links TEXT[] NOT NULL DEFAULT '{}';

CREATE TABLE campaign_clicks (
    id         BIGSERIAL PRIMARY KEY,
    send_id    UUID NOT NULL REFERENCES campaign_sends(id) ON DELETE CASCADE,
    link       INT NOT NULL,              -- index into campaigns.links
    at         TIMESTAMPTZ NOT NULL DEFAULT now(),
    ip_net     CIDR,
    user_agent TEXT,
    bot        BOOLEAN NOT NULL DEFAULT false -- scanner UA or < 2 s after send: kept, but not counted
);
CREATE INDEX campaign_clicks_send_idx ON campaign_clicks(send_id, at);
CREATE INDEX campaign_clicks_at_idx ON campaign_clicks(at);

ALTER TABLE subscribers ADD COLUMN unsubscribed_campaign_id UUID REFERENCES campaigns(id) ON DELETE SET NULL;
CREATE INDEX subscribers_unsub_campaign_idx ON subscribers(unsubscribed_campaign_id);
CREATE INDEX subscribers_created_idx ON subscribers(created_at);
CREATE INDEX subscribers_confirmed_idx ON subscribers(confirmed_at) WHERE confirmed_at IS NOT NULL;
CREATE INDEX subscribers_unsubscribed_idx ON subscribers(unsubscribed_at) WHERE unsubscribed_at IS NOT NULL;
CREATE INDEX orders_channel_idx ON orders(channel, created_at);

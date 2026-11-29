# Deploying Southstar to AWS Lightsail

Target: Sydney (`ap-southeast-2`). ~US$30/mo.

| Resource | Lightsail product | Approx |
|---|---|---|
| App host | Instance, Ubuntu 24.04, 2 GB | $12 |
| Database | Managed PostgreSQL 16, micro | $15 |
| Images | Object storage bucket (5 GB) | $1 |
| CDN | Distribution in front of bucket | $2.50 |
| Email | Amazon SES (same account) | ~$0.10 / 1k |

---

## 1. One-time AWS setup

### 1.1 Database
1. Lightsail → Databases → Create → PostgreSQL 16, Sydney, Standard micro.
2. Name `southstar-db`, master user `southstar`, save the password.
3. Enable **public mode = off** (instance reaches it over the Lightsail private network).
4. Note the endpoint → `DATABASE_URL=postgres://southstar:<pw>@<endpoint>:5432/postgres?sslmode=require`.
5. Backups: automatic, 7-day point-in-time restore (default). Leave on.

### 1.2 Bucket + CDN
1. Lightsail → Storage → Create bucket `southstar-media`, Sydney.
2. Permissions: **Individual objects can be made public** (api uploads with `public-read`).
3. Create access key (bucket → Permissions → Access keys) → `S3_ACCESS_KEY`, `S3_SECRET_KEY`.
4. Networking → Distributions → Create → origin = bucket, caching = "Cache everything". Note domain → `MEDIA_BASE_URL=https://dxxxx.cloudfront.net` (or attach `media.southstar.com.au` with a cert).

### 1.3 Instance
1. Lightsail → Instances → Create → Linux/Ubuntu 24.04, 2 GB plan, Sydney, name `southstar-app`.
2. Networking → attach **static IP**. Firewall: allow 22 (your IP only), 80, 443.
3. Databases → `southstar-db` → allow the instance (same region, private).
4. SSH in and install Docker:
   ```sh
   curl -fsSL https://get.docker.com | sh
   sudo usermod -aG docker ubuntu && newgrp docker
   sudo mkdir -p /opt/southstar && sudo chown ubuntu /opt/southstar
   ```

### 1.4 DNS
Point at the static IP:
- `A southstar.com.au → <static-ip>`
- `A www.southstar.com.au → <static-ip>` (Caddy redirects www → apex)

Caddy issues Let's Encrypt certs automatically once DNS resolves.

### 1.5 SES
1. SES (ap-southeast-2) → Verified identities → add domain `southstar.com.au`, add the DKIM CNAMEs + SPF (`v=spf1 include:amazonses.com ~all`) + DMARC (`v=DMARC1; p=quarantine; rua=mailto:dmarc@southstar.com.au`).
2. Request **production access** (exit sandbox) — mention double opt-in + one-click unsubscribe.
3. IAM user with `ses:SendEmail`, `ses:SendRawEmail` → `SES_ACCESS_KEY`, `SES_SECRET_KEY`.
4. Configuration set `southstar` with bounce/complaint → SNS → `https://southstar.com.au/api/ses/events` (suppresses bad addresses).

### 1.6 Stripe
1. Dashboard → enable payment methods: Cards, Apple Pay, Google Pay, Link, Afterpay/Clearpay. Enable currencies listed in `docs/PLAN.md`.
2. Stripe Tax → register AU GST.
3. Developers → Webhooks → endpoint `https://southstar.com.au/api/stripe/webhook`, events: `checkout.session.completed`, `checkout.session.expired`, `charge.refunded`, `invoice.paid`, `invoice.payment_failed`. Save signing secret.
4. Agentic Commerce: apply for ACP / Shared Payment Tokens in Stripe dashboard; register the store with OpenAI's merchant program, pointing to `https://southstar.com.au/agent`.

---

## 2. Server env

`/opt/southstar/.env` (chmod 600):

```env
DOMAIN=southstar.com.au
PUBLIC_SITE_URL=https://southstar.com.au
DATABASE_URL=postgres://southstar:...@...:5432/postgres?sslmode=require
SESSION_SECRET=<openssl rand -hex 32>
STRIPE_SECRET_KEY=sk_live_...
STRIPE_WEBHOOK_SECRET=whsec_...
PUBLIC_STRIPE_PUBLISHABLE_KEY=pk_live_...
S3_ENDPOINT=https://s3.ap-southeast-2.amazonaws.com
S3_BUCKET=southstar-media
S3_REGION=ap-southeast-2
S3_ACCESS_KEY=...
S3_SECRET_KEY=...
MEDIA_BASE_URL=https://dxxxx.cloudfront.net
SES_REGION=ap-southeast-2
SES_ACCESS_KEY=...
SES_SECRET_KEY=...
MAIL_FROM="Southstar <hello@southstar.com.au>"
CONTACT_INBOX=hello@southstar.com.au
FX_API_URL=https://api.frankfurter.app/latest?from=AUD
# Currencies the ECB doesn't publish (TWD) come from here (PLAN 50). Optional; this is the default.
FX_FALLBACK_URL=https://open.er-api.com/v6/latest/AUD
# AES-256-GCM key for agent platform signing secrets (PLAN 37): 32 bytes as 64 hex chars
# (`openssl rand -hex 32`). Set before creating any platform; changing it makes stored secrets
# unreadable (rotate every platform afterwards). Unset = derived from SESSION_SECRET (dev only).
AGENT_SECRET_KEY=<openssl rand -hex 32>
SEED=0
GHCR_OWNER=kenzokravin
TAG=latest
```

Copy `docker-compose.yml` and `Caddyfile` to `/opt/southstar/`.

### 2.1 Least-privilege database roles (do before launch)

After the first deploy has created the schema, run `docs/db-roles.sql` once as the master user
(`psql "$MASTER_URL" -f docs/db-roles.sql`, passwords edited first). Then in `.env`:

```env
MIGRATE_DATABASE_URL=postgres://southstar_owner:<pw>@<endpoint>:5432/postgres?sslmode=verify-full&sslrootcert=/etc/ssl/rds-ca.pem
DATABASE_URL=postgres://southstar_app:<pw>@<endpoint>:5432/postgres?sslmode=verify-full&sslrootcert=/etc/ssl/rds-ca.pem
```

Migrations run as the owner; the running app can only read/write rows (no `ALTER`, `DROP`, `TRUNCATE`,
trigger changes, or updates/deletes on `audit_log` / `ledger_entries`). Download the AWS RDS CA bundle
to `/etc/ssl/rds-ca.pem` and mount it into the api container so `verify-full` checks the server
certificate. The `web` container no longer reads `.env` (it gets only `PUBLIC_*`, `API_URL`, `ORIGIN`,
`MEDIA_BASE_URL` from compose), so server secrets never reach it. With `PUBLIC_SITE_URL` on https the
api refuses to start without `SESSION_SECRET` and `AGENT_SECRET_KEY`.

---

## 3. CI/CD (GitHub Actions)

`.github/workflows/deploy.yml` on push to `main`:
1. Build `web` + `api` images → push `ghcr.io/<owner>/southstar-web:<sha>` and `-api:<sha>`.
2. SSH to instance → `cd /opt/southstar && TAG=<sha> docker compose pull && TAG=<sha> docker compose up -d && docker image prune -f`.

Repo secrets: `LIGHTSAIL_HOST` (static IP), `LIGHTSAIL_SSH_KEY` (private key, download from Lightsail → Account → SSH keys), `GHCR_TOKEN` not needed (uses `GITHUB_TOKEN`).
On the instance, log in to GHCR once: `echo <PAT with read:packages> | docker login ghcr.io -u <owner> --password-stdin`.

## 4. First deploy

```sh
ssh ubuntu@<static-ip>
cd /opt/southstar
docker compose pull
docker compose up -d                        # api runs migrations on boot
docker compose exec api southstar-api create-admin you@southstar.com.au
curl -s https://southstar.com.au/api/health # {"ok":true}
```

Then: `/admin` → log in → add products, posts, about page, social URLs, discount codes.

## 5. Manual deploy (no CI)

```sh
docker build -t ghcr.io/<owner>/southstar-web:manual web
docker build -t ghcr.io/<owner>/southstar-api:manual api
docker push ghcr.io/<owner>/southstar-web:manual && docker push ghcr.io/<owner>/southstar-api:manual
ssh ubuntu@<ip> 'cd /opt/southstar && TAG=manual docker compose pull && TAG=manual docker compose up -d'
```

## 6. Operations

- **Logs**: `docker compose logs -f api web caddy`
- **Rollback**: `TAG=<previous-sha> docker compose up -d`
- **DB backup (extra)**: Lightsail snapshots are automatic; for an off-site copy: `docker compose exec api sh -c 'pg_dump "$DATABASE_URL"' | gzip > backup-$(date +%F).sql.gz`
- **Restore**: Lightsail → Databases → Restore to point in time → update `DATABASE_URL`.
- **Instance snapshot**: Lightsail → Snapshots → enable automatic daily.
- **Scale**: bump instance to 4 GB; DB to small. Media/CDN scale on their own.
- **FX rates** refresh daily via the api's background job (`FX_API_URL`, with `FX_FALLBACK_URL` for TWD).
- **Agent platforms**: create keys in Admin → Agents → Platforms (superadmin, step-up). Key + signing secret are shown once — send them over a secure channel. Media bucket/CDN: add response headers `X-Content-Type-Options: nosniff`, `Content-Security-Policy: sandbox; default-src 'none'`, `Cross-Origin-Resource-Policy: cross-site` for images (they're embedded by the storefront origin) — PDFs already carry `Content-Disposition: attachment` from upload (S23).
- **Health**: Lightsail → Metrics → alarm on CPU > 80% and status check failed.

## 7. Post-launch checklist

- [ ] Google Search Console + Bing Webmaster: submit `/sitemap.xml`
- [ ] Test `/llms.txt`, `/agent`, `/agent/catalog.json` resolve; check `robots.txt`
- [ ] Rich Results Test on a product page
- [ ] Stripe test-mode order end-to-end, then switch keys to live
- [ ] SES out of sandbox; send a test campaign
- [ ] Lighthouse ≥ 95 on home + product

## 8. Backups (off-site)

1. **Cloudflare R2**: dashboard → R2 → create bucket `southstar-backups` (location hint: Oceania/APAC) → Manage R2 API tokens → create token with *Object Read & Write* on that bucket only → set `R2_ACCOUNT_ID`, `R2_ACCESS_KEY`, `R2_SECRET_KEY`, `R2_BUCKET`. Add lifecycle rule: delete objects older than 400 days.
2. **Lightsail bucket** `southstar-backups` (private) + access key → `BACKUP_S3_*`.
3. **Encryption key** (do this on your own machine, not the server): `age-keygen -o southstar-backup.key` → put the *public* key (`age1…`) in `BACKUP_PUBLIC_KEY`. Store `southstar-backup.key` offline (password manager + USB). Without it backups cannot be read — and without it, neither can an attacker.
4. Restore: download dump → `age -d -i southstar-backup.key dump.age > dump.pgc` → `pg_restore --clean --no-owner -d "$DATABASE_URL" dump.pgc`.

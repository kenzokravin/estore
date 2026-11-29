// sqlx row tuples are the norm here; naming each would add noise.
#![allow(clippy::type_complexity)]

mod attribution;
mod audit;
mod auth;
mod cart;
mod catalog;
mod config;
mod discounts;
mod email;
mod error;
mod fx;
mod gtin;
mod guard;
mod jobs;
mod ledger;
mod money;
mod orders;
mod payment_methods;
mod pdf;
mod refunds;
mod reorder;
mod routes;
mod secretbox;
mod seed;
mod settings;
mod sigv4;
mod socials;
mod state;
mod stock;
mod stripe;
#[cfg(test)]
mod agent_tests;
#[cfg(test)]
mod tenant_tests;

use std::{net::SocketAddr, sync::Arc, time::Duration};

use serde_json::json;
use sqlx::postgres::PgPoolOptions;
use tracing_subscriber::EnvFilter;

use crate::{
    audit::AuditCtx,
    config::Config,
    email::Mailer,
    state::{AppState, Limits},
};

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let _ = dotenvy::dotenv();
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "southstar_api=info,tower_http=info".into()))
        .init();

    let cfg = Config::from_env()?;
    // S19 / DB rule 7: bounded pool, fast acquire failure, per-statement timeout (reports raise it with SET LOCAL).
    let db = PgPoolOptions::new()
        .max_connections(20)
        .acquire_timeout(Duration::from_secs(3))
        .after_connect(|conn, _| {
            Box::pin(async move {
                sqlx::query("SET statement_timeout = '5s'").execute(&mut *conn).await?;
                Ok(())
            })
        })
        .connect(&cfg.database_url)
        .await?;
    // Least privilege (SECURITY S19): with MIGRATE_DATABASE_URL set, schema changes run as the owner
    // role and the app's own login (DATABASE_URL) only needs DML — see docs/db-roles.sql.
    match std::env::var("MIGRATE_DATABASE_URL").ok().filter(|u| !u.is_empty()) {
        Some(url) => {
            let owner = PgPoolOptions::new().max_connections(1).connect(&url).await?;
            sqlx::migrate!("./migrations").run(&owner).await?;
            owner.close().await;
        }
        None => sqlx::migrate!("./migrations").run(&db).await?,
    }
    seed::defaults(&db).await?;

    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("create-admin") => create_admin(&db, args.get(1), args.get(2)).await,
        Some("serve") | None => serve(cfg, db).await,
        Some(other) => anyhow::bail!("unknown command `{other}` (use `serve` or `create-admin <email> [role]`)"),
    }
}

async fn serve(cfg: Config, db: sqlx::PgPool) -> anyhow::Result<()> {
    if cfg.seed {
        seed::demo(&db).await?;
    }
    let http = reqwest::Client::builder().timeout(Duration::from_secs(20)).build()?;
    let state = AppState {
        mailer: Arc::new(Mailer::new(cfg.ses.clone(), cfg.mail_from.clone(), http.clone())),
        limits: Arc::new(Limits::default()),
        cache: AppState::new_cache(),
        db,
        http,
        cfg: Arc::new(cfg),
    };
    fx::spawn(state.clone());
    jobs::spawn(state.clone());

    let addr: SocketAddr = state.cfg.bind.parse()?;
    tracing::info!(%addr, "southstar api listening");
    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, routes::app(state).into_make_service_with_connect_info::<SocketAddr>())
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await?;
    Ok(())
}

/// `southstar-api create-admin <email> [superadmin|admin]` — password from `ADMIN_PASSWORD` or prompt.
async fn create_admin(db: &sqlx::PgPool, email: Option<&String>, role: Option<&String>) -> anyhow::Result<()> {
    let email = email.ok_or_else(|| anyhow::anyhow!("usage: create-admin <email> [role]"))?.trim().to_ascii_lowercase();
    let role = role.map(String::as_str).unwrap_or(auth::SUPERADMIN);
    anyhow::ensure!(auth::ROLES.contains(&role), "role must be superadmin or admin");
    let pw = match std::env::var("ADMIN_PASSWORD") {
        Ok(p) if !p.is_empty() => p,
        _ => {
            let p = rpassword::prompt_password("Password (12+ chars): ")?;
            let c = rpassword::prompt_password("Confirm: ")?;
            anyhow::ensure!(p == c, "passwords don't match");
            p
        }
    };
    anyhow::ensure!(pw.len() >= 12, "password must be at least 12 characters");
    let hash = auth::hash_password(&pw)?;
    let mut tx = db.begin().await?;
    let (id,): (uuid::Uuid,) = sqlx::query_as(
        "INSERT INTO admins (email, password_hash, role, status) VALUES ($1,$2,$3,'active')
         ON CONFLICT (email) DO UPDATE SET password_hash = EXCLUDED.password_hash, role = EXCLUDED.role, status = 'active',
           deactivated_at = NULL RETURNING id",
    )
    .bind(&email)
    .bind(&hash)
    .bind(role)
    .fetch_one(&mut *tx)
    .await?;
    let ctx = AuditCtx { actor_type: "system", actor_id: None, actor_email: Some("cli".into()), ip: None, user_agent: Some("create-admin".into()) };
    // S21: a (re)set password ends every existing session for that account.
    auth::revoke_admin(&mut tx, id).await?;
    audit::record(&mut tx, &ctx, "admin.create", "admin", Some(id.to_string()), None, Some(json!({"email": email, "role": role}))).await?;
    tx.commit().await?;
    println!("admin {email} ({role}) ready");
    Ok(())
}

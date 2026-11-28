pub mod account;
pub mod admin;
pub mod agent;
pub mod cart;
pub mod checkout;
pub mod contact;
pub mod email_track;
pub mod partners;
pub mod payment_methods;
pub mod public;
pub mod ses;
pub mod stripe_webhook;
pub mod subscribe;
pub mod visit;

use axum::{extract::DefaultBodyLimit, middleware, Router};
use tower_http::{compression::CompressionLayer, services::ServeDir, trace::TraceLayer};

use crate::{guard, state::AppState};

pub fn app(state: AppState) -> Router {
    let cached = public::router().merge(admin::sales::public_router()).layer(middleware::from_fn_with_state(state.clone(), guard::cache_public));
    let api = Router::new()
        .merge(cached)
        .merge(cart::router())
        .merge(checkout::router())
        .merge(subscribe::router())
        .merge(email_track::router())
        .merge(contact::router())
        .merge(visit::router())
        .merge(account::router())
        .merge(partners::router())
        .merge(payment_methods::router())
        .merge(stripe_webhook::router())
        .merge(ses::router())
        .nest("/admin", admin::router(state.clone()))
        .nest_service(
            "/uploads",
            Router::<()>::new().fallback_service(ServeDir::new(&state.cfg.upload_dir)).layer(middleware::from_fn(guard::media_headers)),
        );

    Router::new()
        .nest("/api", api)
        .merge(agent::router(state.clone()))
        .layer(middleware::from_fn_with_state(state.clone(), guard::session_cookie))
        .layer(DefaultBodyLimit::max(1024 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), guard::origin_check))
        .layer(middleware::from_fn_with_state(state.clone(), guard::global_limit))
        .layer(middleware::from_fn(guard::timeout))
        .layer(CompressionLayer::new())
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

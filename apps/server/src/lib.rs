//! `papyrion-server` library — self-hosted Papyrion remote API server.
//!
//! Exposes the HTTP router (`routes::build_router`), server state/config,
//! SQLite server schema, and an Axum serve helper so integration tests (and the
//! Phase 11 `papyrion-sync` clients) can spin up the server in-process on an
//! ephemeral `tokio::net::TcpListener`.

pub mod auth;
pub mod config;
pub mod db;
pub mod routes;
pub mod state;

pub use auth::AuthUser;
pub use config::ServerConfig;
pub use routes::build_router;
pub use state::ServerState;

use std::sync::Arc;

use tokio::net::TcpListener;

/// Serves the Papyrion API on an existing `TcpListener` with graceful shutdown
/// on `SIGINT`/`SIGTERM`.
///
/// Integration tests can bind `127.0.0.1:0`, obtain the local address, and
/// spawn this future on a Tokio task.
pub async fn serve(listener: TcpListener, state: Arc<ServerState>) -> std::io::Result<()> {
    let app = routes::build_router(state);
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
}

/// Resolves when the process receives `SIGINT` (Ctrl-C) or `SIGTERM` (Unix).
pub async fn shutdown_signal() {
    let ctrl_c = async {
        if let Err(err) = tokio::signal::ctrl_c().await {
            tracing::warn!(error = %err, "failed to install Ctrl-C handler");
        }
    };

    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut sig) => {
                sig.recv().await;
            }
            Err(err) => {
                tracing::warn!(error = %err, "failed to install SIGTERM handler");
                std::future::pending::<()>().await;
            }
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }

    tracing::info!("shutdown signal received");
}

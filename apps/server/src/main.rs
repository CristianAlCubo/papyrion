use std::sync::Arc;

use papyrion_server::{ServerConfig, ServerState};
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    let config = ServerConfig::from_env();
    let bind_addr = config.bind_addr.clone();
    let data_dir = config.data_dir.clone();
    let allow_registration = config.allow_registration;

    let state = ServerState::new(config).map_err(|err| anyhow::anyhow!("{err}"))?;
    let listener = tokio::net::TcpListener::bind(&bind_addr)
        .await
        .map_err(|err| anyhow::anyhow!("bind {bind_addr}: {err}"))?;
    let local_addr = listener
        .local_addr()
        .map_err(|err| anyhow::anyhow!("local_addr: {err}"))?;

    tracing::info!(
        %local_addr,
        data_dir = %data_dir.display(),
        allow_registration,
        version = env!("CARGO_PKG_VERSION"),
        "papyrion-server listening"
    );

    papyrion_server::serve(listener, Arc::clone(&state)).await?;
    Ok(())
}

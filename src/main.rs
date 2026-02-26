// src/main.rs

use axum::{routing::get, Json, Router};
use serde::Serialize;
use std::net::SocketAddr;
use sysinfo::{CpuRefreshKind, Disks, MemoryRefreshKind, RefreshKind, System};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt};

#[derive(Serialize)]
struct Health {
    status: &'static str,
}

#[derive(Serialize)]
struct DiskMetric {
    name: String,
    mount_point: String,
    total_bytes: u64,
    available_bytes: u64,
}

#[derive(Serialize)]
struct Metrics {
    hostname: String,
    uptime_seconds: u64,

    cpu_usage_percent: f32,
    cpu_cores: usize,

    mem_total_bytes: u64,
    mem_used_bytes: u64,

    disks: Vec<DiskMetric>,
}

async fn healthz() -> Json<Health> {
    Json(Health { status: "ok" })
}

async fn metrics() -> Json<Metrics> {
    // Refresh CPU + memory + basic system info
    let refresh = RefreshKind::new()
        .with_cpu(CpuRefreshKind::everything())
        .with_memory(MemoryRefreshKind::everything());

    let mut sys = System::new_with_specifics(refresh);

    // sysinfo's CPU usage needs two refreshes with a short pause
    sys.refresh_cpu();
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    sys.refresh_cpu();

    sys.refresh_memory();

    let hostname = System::host_name().unwrap_or_else(|| "unknown".to_string());
    let uptime_seconds = System::uptime();

    let cpu_usage_percent = sys.global_cpu_info().cpu_usage();
    let cpu_cores = sys.cpus().len();

    // sysinfo returns KiB for memory
    let mem_total_bytes = sys.total_memory() * 1024;
    let mem_used_bytes = sys.used_memory() * 1024;

    // Disks are separate in sysinfo 0.30+
    let disks = Disks::new_with_refreshed_list();
    let disk_metrics = disks
        .iter()
        .map(|d| DiskMetric {
            name: d.name().to_string_lossy().to_string(),
            mount_point: d.mount_point().to_string_lossy().to_string(),
            total_bytes: d.total_space(),
            available_bytes: d.available_space(),
        })
        .collect();

    Json(Metrics {
        hostname,
        uptime_seconds,
        cpu_usage_percent,
        cpu_cores,
        mem_total_bytes,
        mem_used_bytes,
        disks: disk_metrics,
    })
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "pipulse=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let app = Router::new()
        .route("/", get(|| async { "PiPulse is alive. Try /metrics or /healthz\n" }))
        .route("/healthz", get(healthz))
        .route("/metrics", get(metrics));

    let addr = SocketAddr::from(([0, 0, 0, 0], 8080));
    tracing::info!("listening on http://{}", addr);

    let listener = tokio::net::TcpListener::bind(addr).await?;
    axum::serve(listener, app).await?;
    Ok(())
}

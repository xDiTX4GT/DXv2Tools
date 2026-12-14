pub mod app;
pub mod config;
pub mod db;
pub mod dto;
pub mod error;
pub mod extractors;
pub mod middleware;
pub mod python;
pub mod routes;
pub mod services;
pub mod state;
pub mod validation;

/// Prefix publik untuk service Rust.
///
/// Nilai ini harus sama dengan rewrite `/rust-api/(.*)` di `vercel.json`.
/// Prefix khusus dipakai agar tidak bertabrakan dengan catch-all frontend
/// maupun route `/api/*` milik backend FastAPI.
pub const API_PREFIX: &str = "/rust-api";

pub use app::app;

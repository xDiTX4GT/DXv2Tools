use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use axum::{
    extract::{ConnectInfo, Extension},
    http::HeaderMap,
};

use crate::error::{AppError, AppResult};

pub const LIMIT_MESSAGE: &str = "Too many requests, please try again later. (5 per 1 minute)";

struct WindowEntry {
    count: u32,
    reset_at: Instant,
}

/// Fixed-window in-memory limiter (mirip SlowAPI default). Dibatasi per
/// instance; shared store dapat ditambahkan nanti tanpa mengubah handler.
pub struct RateLimiter {
    window: Duration,
    max: u32,
    state: Mutex<HashMap<String, WindowEntry>>,
}

impl RateLimiter {
    pub fn new(max: u32, window: Duration) -> Self {
        Self {
            window,
            max,
            state: Mutex::new(HashMap::new()),
        }
    }

    pub fn check(&self, key: &str) -> bool {
        let now = Instant::now();
        let mut entries = self
            .state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        if entries.len() > 10_000 {
            entries.retain(|_, entry| entry.reset_at > now);
        }

        let entry = entries
            .entry(key.to_string())
            .or_insert_with(|| WindowEntry {
                count: 0,
                reset_at: now + self.window,
            });

        if now >= entry.reset_at {
            entry.count = 0;
            entry.reset_at = now + self.window;
        }

        if entry.count >= self.max {
            return false;
        }

        entry.count += 1;
        true
    }

    /// Dipanggil setelah validasi request, seperti SlowAPI yang membungkus
    /// fungsi endpoint (request 422 tidak memakai kuota rate limit).
    pub fn enforce(
        &self,
        headers: &HeaderMap,
        connect: Option<&ConnectInfo<SocketAddr>>,
    ) -> AppResult<()> {
        if self.check(&client_key(headers, connect)) {
            Ok(())
        } else {
            Err(AppError::message(
                axum::http::StatusCode::TOO_MANY_REQUESTS,
                LIMIT_MESSAGE,
            ))
        }
    }
}

fn client_key(headers: &HeaderMap, connect: Option<&ConnectInfo<SocketAddr>>) -> String {
    if let Some(value) = headers
        .get("x-forwarded-for")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(',').next())
    {
        let value = value.trim();
        if !value.is_empty() {
            return value.to_string();
        }
    }

    if let Some(value) = headers
        .get("x-real-ip")
        .and_then(|value| value.to_str().ok())
    {
        let value = value.trim();
        if !value.is_empty() {
            return value.to_string();
        }
    }

    if let Some(ConnectInfo(address)) = connect {
        return address.ip().to_string();
    }

    "unknown".to_string()
}

/// Ekstraktor opsional untuk peer address; hanya tersedia di server lokal.
pub type OptionalConnectInfo = Option<Extension<ConnectInfo<SocketAddr>>>;

pub fn connect_ref(connect: &OptionalConnectInfo) -> Option<&ConnectInfo<SocketAddr>> {
    connect.as_ref().map(|Extension(info)| info)
}

pub type SharedRateLimiter = Arc<RateLimiter>;

#[cfg(test)]
mod tests {
    use super::RateLimiter;
    use std::time::Duration;

    #[test]
    fn fixed_window_allows_five_then_rejects() {
        let limiter = RateLimiter::new(5, Duration::from_secs(60));

        for _ in 0..5 {
            assert!(limiter.check("203.0.113.1"));
        }

        assert!(!limiter.check("203.0.113.1"));
        assert!(limiter.check("203.0.113.2"));
    }
}

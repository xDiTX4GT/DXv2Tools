use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct HealthChecks {
    pub backend: String,
    pub database: String,
}

#[derive(Debug, Serialize)]
pub struct HealthResponse {
    pub status: String,
    pub checks: HealthChecks,
    pub timestamp: String,
}

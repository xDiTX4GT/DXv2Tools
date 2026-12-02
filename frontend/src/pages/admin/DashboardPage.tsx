import { useCallback, useEffect, useState } from "react";
import {
  AdminAuthError,
  adminRequest,
  type DashboardData,
} from "./adminApi";

interface DashboardPageProps {
  onUnauthorized: () => void;
}

function formatNumber(value: number): string {
  return new Intl.NumberFormat("en-US").format(value);
}

export default function DashboardPage({ onUnauthorized }: DashboardPageProps) {
  const [data, setData] = useState<DashboardData | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);

    try {
      setData(await adminRequest<DashboardData>("/dashboard"));
    } catch (err) {
      if (err instanceof AdminAuthError) {
        onUnauthorized();
        return;
      }

      setError(err instanceof Error ? err.message : "Failed to load dashboard.");
    } finally {
      setLoading(false);
    }
  }, [onUnauthorized]);

  useEffect(() => {
    void load();
  }, [load]);

  const healthOk = data?.health.status === "ok";

  return (
    <div className="admin-content">
      {error && (
        <div className="admin-alert error">
          <span>{error}</span>
        </div>
      )}

      {loading && !data ? (
        <div className="admin-card admin-loading">
          <span className="admin-spinner" />
          Loading dashboard…
        </div>
      ) : data ? (
        <>
          <div className="admin-stats-grid">
            <div className="admin-stat-card">
              <div className="admin-stat-icon">
                <svg
                  width="19"
                  height="19"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.9"
                  viewBox="0 0 24 24"
                >
                  <path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2" />
                  <circle cx="9" cy="7" r="4" />
                  <path d="M23 21v-2a4 4 0 0 0-3-3.87" />
                  <path d="M16 3.13a4 4 0 0 1 0 7.75" />
                </svg>
              </div>
              <div className="admin-stat-value">{formatNumber(data.total_users)}</div>
              <div className="admin-stat-label">Registered users</div>
            </div>

            <div className="admin-stat-card">
              <div className="admin-stat-icon">
                <svg
                  width="19"
                  height="19"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.9"
                  viewBox="0 0 24 24"
                >
                  <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" />
                  <polyline points="7 10 12 15 17 10" />
                  <line x1="12" y1="15" x2="12" y2="3" />
                </svg>
              </div>
              <div className="admin-stat-value">
                {formatNumber(data.unique_games_today)}
              </div>
              <div className="admin-stat-label">
                Games downloaded today · {formatNumber(data.downloads_today)} downloads
              </div>
            </div>

            <div className="admin-stat-card">
              <div className="admin-stat-icon">
                <svg
                  width="19"
                  height="19"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.9"
                  viewBox="0 0 24 24"
                >
                  <ellipse cx="12" cy="5" rx="9" ry="3" />
                  <path d="M21 12c0 1.66-4 3-9 3s-9-1.34-9-3" />
                  <path d="M3 5v14c0 1.66 4 3 9 3s9-1.34 9-3V5" />
                </svg>
              </div>
              <div className="admin-stat-value">
                {formatNumber(data.total_downloads)}
              </div>
              <div className="admin-stat-label">Total downloads recorded</div>
            </div>

            <div className={`admin-stat-card ${healthOk ? "ok" : "bad"}`}>
              <div className="admin-stat-icon">
                <svg
                  width="19"
                  height="19"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.9"
                  viewBox="0 0 24 24"
                >
                  <path d="M22 12h-4l-3 9L9 3l-3 9H2" />
                </svg>
              </div>
              <div className="admin-stat-value">{healthOk ? "Healthy" : "Degraded"}</div>
              <div className="admin-stat-label">Service health</div>
              <div className="admin-health-list">
                <span className={`admin-health-pill ${data.health.backend === "ok" ? "" : "bad"}`}>
                  <span className="admin-dot" />
                  Backend
                </span>
                <span className={`admin-health-pill ${data.health.database === "ok" ? "" : "bad"}`}>
                  <span className="admin-dot" />
                  Database
                </span>
              </div>
            </div>
          </div>

          <div className="admin-card">
            <div className="admin-card-header">
              <div>
                <div className="admin-card-title">Overview</div>
                <p className="admin-card-subtitle">
                  Downloads are counted per successful manifest download. Daily limits reset
                  automatically at 00:00 UTC.
                </p>
              </div>
              <button
                type="button"
                className="admin-button"
                onClick={() => void load()}
                disabled={loading}
              >
                <svg
                  width="14"
                  height="14"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="2"
                  viewBox="0 0 24 24"
                >
                  <path d="M23 4v6h-6" />
                  <path d="M1 20v-6h6" />
                  <path d="M3.51 9a9 9 0 0 1 14.85-3.36L23 10" />
                  <path d="M1 14l4.64 4.36A9 9 0 0 0 20.49 15" />
                </svg>
                {loading ? "Refreshing…" : "Refresh"}
              </button>
            </div>
            <p className="admin-hint">
              Last updated:{" "}
              {new Date(data.generated_at).toLocaleString("en-US", {
                dateStyle: "medium",
                timeStyle: "short",
              })}
            </p>
          </div>
        </>
      ) : null}
    </div>
  );
}

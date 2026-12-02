import { useCallback, useEffect, useState, type FormEvent } from "react";
import {
  AdminAuthError,
  adminRequest,
  type HubcapUsage,
  type RyuuUsage,
  type SourceSettings as SourceSettingsData,
} from "./adminApi";

interface SourceSettingsProps {
  onUnauthorized: () => void;
}

function percent(used: number, limit: number): number {
  if (limit <= 0) return 0;
  return Math.min(100, Math.max(0, (used / limit) * 100));
}

function formatReset(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds <= 0) return "Resets soon";

  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);

  if (hours > 0) return `Resets in ${hours}h ${minutes}m`;

  return `Resets in ${Math.max(1, minutes)}m`;
}

function formatExpiry(value?: string | null): string {
  if (!value) return "—";

  const date = new Date(value);

  if (Number.isNaN(date.getTime())) return "—";

  return date.toLocaleString("en-US", {
    dateStyle: "medium",
    timeStyle: "short",
  });
}

export default function SourceSettings({ onUnauthorized }: SourceSettingsProps) {
  const [hubcapKey, setHubcapKey] = useState("");
  const [hubcapCookie, setHubcapCookie] = useState("");
  const [ryuuCookie, setRyuuCookie] = useState("");
  const [showHubcap, setShowHubcap] = useState(false);
  const [showHubcapCookie, setShowHubcapCookie] = useState(false);
  const [showRyuu, setShowRyuu] = useState(false);
  const [hubcapUsage, setHubcapUsage] = useState<HubcapUsage | null>(null);
  const [ryuuUsage, setRyuuUsage] = useState<RyuuUsage | null>(null);
  const [hubcapError, setHubcapError] = useState<string | null>(null);
  const [ryuuError, setRyuuError] = useState<string | null>(null);
  const [loading, setLoading] = useState(true);
  const [refreshingUsage, setRefreshingUsage] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const loadUsage = useCallback(async () => {
    setRefreshingUsage(true);

    const [hubcapResult, ryuuResult] = await Promise.allSettled([
      adminRequest<HubcapUsage>("/hubcap/usage"),
      adminRequest<RyuuUsage>("/ryuu/usage"),
    ]);

    const unauthorized = [hubcapResult, ryuuResult].some(
      (result) =>
        result.status === "rejected" && result.reason instanceof AdminAuthError,
    );

    if (unauthorized) {
      setRefreshingUsage(false);
      onUnauthorized();
      return;
    }

    if (hubcapResult.status === "fulfilled") {
      setHubcapUsage(hubcapResult.value);
      setHubcapError(null);
    } else {
      setHubcapUsage(null);
      setHubcapError(
        hubcapResult.reason instanceof Error
          ? hubcapResult.reason.message
          : "Failed to load Hubcap usage.",
      );
    }

    if (ryuuResult.status === "fulfilled") {
      setRyuuUsage(ryuuResult.value);
      setRyuuError(null);
    } else {
      setRyuuUsage(null);
      setRyuuError(
        ryuuResult.reason instanceof Error
          ? ryuuResult.reason.message
          : "Failed to load Ryuu usage.",
      );
    }

    setRefreshingUsage(false);
  }, [onUnauthorized]);

  useEffect(() => {
    let cancelled = false;

    const load = async () => {
      setLoading(true);

      try {
        const data = await adminRequest<SourceSettingsData>("/settings/source");

        if (!cancelled) {
          setHubcapKey(data.hubcap_api_key);
          setHubcapCookie(data.hubcap_cookie);
          setRyuuCookie(data.ryuu_cookie);
        }
      } catch (err) {
        if (err instanceof AdminAuthError) {
          onUnauthorized();
          return;
        }

        if (!cancelled) {
          setError(err instanceof Error ? err.message : "Failed to load source settings.");
        }
      } finally {
        if (!cancelled) {
          setLoading(false);
        }
      }
    };

    void load();
    void loadUsage();

    return () => {
      cancelled = true;
    };
  }, [loadUsage, onUnauthorized]);

  const handleSave = async (event: FormEvent) => {
    event.preventDefault();
    setSaving(true);
    setError(null);
    setNotice(null);

    try {
      const data = await adminRequest<SourceSettingsData>("/settings/source", {
        method: "PUT",
        body: {
          hubcap_api_key: hubcapKey,
          hubcap_cookie: hubcapCookie,
          ryuu_cookie: ryuuCookie,
        },
      });

      setHubcapKey(data.hubcap_api_key);
      setHubcapCookie(data.hubcap_cookie);
      setRyuuCookie(data.ryuu_cookie);
      setNotice("Source settings saved.");
      void loadUsage();
    } catch (err) {
      if (err instanceof AdminAuthError) {
        onUnauthorized();
        return;
      }

      setError(err instanceof Error ? err.message : "Failed to save source settings.");
    } finally {
      setSaving(false);
    }
  };

  const hubcapLimit = hubcapUsage?.daily_limit ?? 0;
  const hubcapUsed = hubcapUsage?.daily_usage ?? 0;
  const hubcapRemaining = Math.max(0, hubcapLimit - hubcapUsed);
  const hubcapPercent = percent(hubcapUsed, hubcapLimit);

  const ryuuLimit = ryuuUsage?.limit ?? 0;
  const ryuuUsed = ryuuUsage?.count ?? 0;
  const ryuuRemaining = ryuuUsage?.remaining ?? 0;
  const ryuuPercent = percent(ryuuUsed, ryuuLimit);

  return (
    <div className="admin-content">
      {error && <div className="admin-alert error">{error}</div>}
      {notice && <div className="admin-alert success">{notice}</div>}

      <div className="admin-card">
        <div className="admin-card-header">
          <div>
            <div className="admin-card-title">Source manifest settings</div>
            <p className="admin-card-subtitle">
              Credentials used by the backend when downloading manifests from Hubcap and
              Ryuu. Changes apply immediately to new download requests.
            </p>
          </div>
        </div>

        {loading ? (
          <div className="admin-loading">
            <span className="admin-spinner" />
            Loading source settings…
          </div>
        ) : (
          <form onSubmit={handleSave}>
            <div className="admin-form-grid">
              <div className="admin-field wide">
                <label className="admin-label" htmlFor="hubcap-key">
                  Hubcap API key
                </label>
                <div className="admin-secret-row">
                  <input
                    id="hubcap-key"
                    className="admin-input"
                    type={showHubcap ? "text" : "password"}
                    value={hubcapKey}
                    onChange={(event) => setHubcapKey(event.target.value)}
                    placeholder="smm_…"
                    autoComplete="off"
                    spellCheck={false}
                  />
                  <button
                    type="button"
                    className="admin-button ghost"
                    onClick={() => setShowHubcap((value) => !value)}
                  >
                    {showHubcap ? "Hide" : "Show"}
                  </button>
                </div>
                <span className="admin-hint">
                  Bearer token for hubcapmanifest.com. Leave empty to disable Hubcap as a
                  manifest source.
                </span>
              </div>

              <div className="admin-field wide">
                <label className="admin-label" htmlFor="hubcap-cookie">
                  Hubcap cookie
                </label>
                <div className="admin-secret-row">
                  <input
                    id="hubcap-cookie"
                    className="admin-input"
                    type={showHubcapCookie ? "text" : "password"}
                    value={hubcapCookie}
                    onChange={(event) => setHubcapCookie(event.target.value)}
                    placeholder="session=…"
                    autoComplete="off"
                    spellCheck={false}
                  />
                  <button
                    type="button"
                    className="admin-button ghost"
                    onClick={() => setShowHubcapCookie((value) => !value)}
                  >
                    {showHubcapCookie ? "Hide" : "Show"}
                  </button>
                </div>
                <span className="admin-hint">
                  Cookie header used by the library-stats endpoint on hubcapmanifest.com.
                  Not used for manifest downloads.
                </span>
              </div>

              <div className="admin-field wide">
                <label className="admin-label" htmlFor="ryuu-cookie">
                  Ryuu cookie
                </label>
                <div className="admin-secret-row">
                  <input
                    id="ryuu-cookie"
                    className="admin-input"
                    type={showRyuu ? "text" : "password"}
                    value={ryuuCookie}
                    onChange={(event) => setRyuuCookie(event.target.value)}
                    placeholder="session=…"
                    autoComplete="off"
                    spellCheck={false}
                  />
                  <button
                    type="button"
                    className="admin-button ghost"
                    onClick={() => setShowRyuu((value) => !value)}
                  >
                    {showRyuu ? "Hide" : "Show"}
                  </button>
                </div>
                <span className="admin-hint">
                  Cookie header sent to generator.ryuu.lol. Leave empty to disable Ryuu as a
                  manifest source.
                </span>
              </div>
            </div>

            <div className="admin-actions-row">
              <button type="submit" className="admin-button primary" disabled={saving}>
                {saving ? "Saving…" : "Save source settings"}
              </button>
            </div>
          </form>
        )}
      </div>

      <div className="admin-card">
        <div className="admin-card-header">
          <div>
            <div className="admin-card-title">API usage</div>
            <p className="admin-card-subtitle">
              Remaining daily quota reported by each manifest source.
            </p>
          </div>
          <button
            type="button"
            className="admin-button"
            onClick={() => void loadUsage()}
            disabled={refreshingUsage}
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
            {refreshingUsage ? "Refreshing…" : "Refresh usage"}
          </button>
        </div>

        <div className="admin-usage-grid">
          <div className="admin-usage-card">
            <div className="admin-usage-head">
              <div>
                <div className="admin-usage-name">Hubcap</div>
                <div className="admin-usage-sub">hubcapmanifest.com</div>
              </div>
              {hubcapUsage?.can_make_requests === false && (
                <span className="admin-badge bad">
                  <span className="admin-dot" />
                  Blocked
                </span>
              )}
            </div>

            {hubcapError ? (
              <div className="admin-alert error">{hubcapError}</div>
            ) : hubcapUsage ? (
              <>
                <div className="admin-usage-main">
                  <strong>{hubcapRemaining}</strong>
                  <span>remaining / {hubcapLimit} today</span>
                </div>
                <div className="admin-usage-bar">
                  <span
                    className={hubcapPercent >= 80 ? "high" : ""}
                    style={{ width: `${hubcapPercent}%` }}
                  />
                </div>
                <div className="admin-usage-meta">
                  <span>
                    Used: <strong>{hubcapUsed}</strong>
                  </span>
                  <span>
                    Role limit: <strong>{hubcapUsage.role_daily_limit ?? "—"}</strong>
                  </span>
                  <span>
                    Key expires: <strong>{formatExpiry(hubcapUsage.api_key_expires_at)}</strong>
                  </span>
                  <span>
                    Auto update:{" "}
                    <strong>{hubcapUsage.auto_update_enabled ? "On" : "Off"}</strong>
                  </span>
                </div>
              </>
            ) : (
              <div className="admin-hint">No usage data available.</div>
            )}
          </div>

          <div className="admin-usage-card">
            <div className="admin-usage-head">
              <div>
                <div className="admin-usage-name">Ryuu</div>
                <div className="admin-usage-sub">generator.ryuu.lol</div>
              </div>
            </div>

            {ryuuError ? (
              <div className="admin-alert error">{ryuuError}</div>
            ) : ryuuUsage ? (
              <>
                <div className="admin-usage-main">
                  <strong>{ryuuRemaining}</strong>
                  <span>remaining / {ryuuLimit} today</span>
                </div>
                <div className="admin-usage-bar">
                  <span
                    className={ryuuPercent >= 80 ? "high" : ""}
                    style={{ width: `${ryuuPercent}%` }}
                  />
                </div>
                <div className="admin-usage-meta">
                  <span>
                    Used: <strong>{ryuuUsed}</strong>
                  </span>
                  <span>{formatReset(ryuuUsage.reset_in_seconds)}</span>
                </div>
              </>
            ) : (
              <div className="admin-hint">No usage data available.</div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
}

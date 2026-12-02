import { useCallback, useEffect, useState, type FormEvent } from "react";
import {
  AdminAuthError,
  adminRequest,
  type DiscordRoleLimit,
  type DiscordSettings as DiscordSettingsData,
} from "./adminApi";

interface DiscordSettingsProps {
  onUnauthorized: () => void;
}

interface RoleLimitRow {
  role_id: string;
  role_name: string;
  daily_limit: string;
}

function toRows(roleLimits: DiscordRoleLimit[]): RoleLimitRow[] {
  return roleLimits.map((role) => ({
    role_id: role.role_id,
    role_name: role.role_name,
    daily_limit: String(role.daily_limit),
  }));
}

export default function DiscordSettings({ onUnauthorized }: DiscordSettingsProps) {
  const [guildId, setGuildId] = useState("");
  const [defaultLimit, setDefaultLimit] = useState("3");
  const [roleLimits, setRoleLimits] = useState<RoleLimitRow[]>([]);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);

    try {
      const data = await adminRequest<DiscordSettingsData>("/settings/discord");
      setGuildId(data.guild_id);
      setDefaultLimit(String(data.default_daily_limit));
      setRoleLimits(toRows(data.role_limits));
    } catch (err) {
      if (err instanceof AdminAuthError) {
        onUnauthorized();
        return;
      }

      setError(err instanceof Error ? err.message : "Failed to load Discord settings.");
    } finally {
      setLoading(false);
    }
  }, [onUnauthorized]);

  useEffect(() => {
    void load();
  }, [load]);

  const updateRow = (index: number, partial: Partial<RoleLimitRow>) => {
    setRoleLimits((current) =>
      current.map((row, rowIndex) =>
        rowIndex === index ? { ...row, ...partial } : row,
      ),
    );
  };

  const addRow = () => {
    setRoleLimits((current) => [
      ...current,
      { role_id: "", role_name: "", daily_limit: defaultLimit || "3" },
    ]);
  };

  const removeRow = (index: number) => {
    setRoleLimits((current) => current.filter((_, rowIndex) => rowIndex !== index));
  };

  const handleSave = async (event: FormEvent) => {
    event.preventDefault();
    setError(null);
    setNotice(null);

    const parsedDefault = Number.parseInt(defaultLimit, 10);

    if (!Number.isFinite(parsedDefault) || parsedDefault < 0) {
      setError("Default daily limit must be 0 or more.");
      return;
    }

    const prepared: DiscordRoleLimit[] = [];
    const seen = new Set<string>();

    for (const row of roleLimits) {
      const roleId = row.role_id.trim();

      if (!roleId) continue;

      if (seen.has(roleId)) {
        setError(`Role ID ${roleId} is listed more than once.`);
        return;
      }

      const limit = Number.parseInt(row.daily_limit, 10);

      if (!Number.isFinite(limit) || limit < 0) {
        setError(`Daily limit for role ${roleId} must be 0 or more.`);
        return;
      }

      seen.add(roleId);
      prepared.push({
        role_id: roleId,
        role_name: row.role_name.trim(),
        daily_limit: limit,
      });
    }

    setSaving(true);

    try {
      const data = await adminRequest<DiscordSettingsData>("/settings/discord", {
        method: "PUT",
        body: {
          guild_id: guildId.trim(),
          default_daily_limit: parsedDefault,
          role_limits: prepared,
        },
      });

      setGuildId(data.guild_id);
      setDefaultLimit(String(data.default_daily_limit));
      setRoleLimits(toRows(data.role_limits));
      setNotice("Discord settings saved.");
    } catch (err) {
      if (err instanceof AdminAuthError) {
        onUnauthorized();
        return;
      }

      setError(err instanceof Error ? err.message : "Failed to save Discord settings.");
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="admin-content">
      {error && <div className="admin-alert error">{error}</div>}
      {notice && <div className="admin-alert success">{notice}</div>}

      <div className="admin-alert info">
        Users must be a member of the configured Discord server before they can download
        manifests. When a user has more than one configured role, the highest limit is used.
      </div>

      {loading ? (
        <div className="admin-card admin-loading">
          <span className="admin-spinner" />
          Loading Discord settings…
        </div>
      ) : (
        <form onSubmit={handleSave} className="admin-content">
          <div className="admin-card">
            <div className="admin-card-header">
              <div>
                <div className="admin-card-title">Discord server</div>
                <p className="admin-card-subtitle">
                  The guild ID used to verify membership and read member roles during Discord
                  login.
                </p>
              </div>
            </div>

            <div className="admin-form-grid">
              <div className="admin-field">
                <label className="admin-label" htmlFor="guild-id">
                  Guild ID
                </label>
                <input
                  id="guild-id"
                  className="admin-input"
                  value={guildId}
                  onChange={(event) => setGuildId(event.target.value)}
                  placeholder="e.g. 123456789012345678"
                  autoComplete="off"
                  spellCheck={false}
                />
                <span className="admin-hint">
                  Right-click the server icon in Discord and choose Copy Server ID.
                </span>
              </div>

              <div className="admin-field">
                <label className="admin-label" htmlFor="default-limit">
                  Default daily limit
                </label>
                <input
                  id="default-limit"
                  className="admin-input"
                  type="number"
                  min={0}
                  value={defaultLimit}
                  onChange={(event) => setDefaultLimit(event.target.value)}
                />
                <span className="admin-hint">
                  Used for users who do not match any configured role below.
                </span>
              </div>
            </div>
          </div>

          <div className="admin-card">
            <div className="admin-card-header">
              <div>
                <div className="admin-card-title">Role-based daily limits</div>
                <p className="admin-card-subtitle">
                  Map Discord role IDs to a number of manifest downloads per day.
                </p>
              </div>
              <button type="button" className="admin-button" onClick={addRow}>
                <svg
                  width="14"
                  height="14"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="2"
                  viewBox="0 0 24 24"
                >
                  <line x1="12" y1="5" x2="12" y2="19" />
                  <line x1="5" y1="12" x2="19" y2="12" />
                </svg>
                Add role
              </button>
            </div>

            {roleLimits.length === 0 ? (
              <div className="admin-empty">
                No role limits configured yet. Users will use the default daily limit.
              </div>
            ) : (
              <div className="admin-role-rows">
                {roleLimits.map((row, index) => (
                  <div className="admin-role-row" key={`role-row-${index}`}>
                    <div className="admin-field">
                      <label className="admin-label" htmlFor={`role-id-${index}`}>
                        Role ID
                      </label>
                      <input
                        id={`role-id-${index}`}
                        className="admin-input"
                        value={row.role_id}
                        onChange={(event) =>
                          updateRow(index, { role_id: event.target.value })
                        }
                        placeholder="e.g. 123456789012345678"
                        autoComplete="off"
                        spellCheck={false}
                      />
                    </div>

                    <div className="admin-field">
                      <label className="admin-label" htmlFor={`role-name-${index}`}>
                        Label
                      </label>
                      <input
                        id={`role-name-${index}`}
                        className="admin-input"
                        value={row.role_name}
                        onChange={(event) =>
                          updateRow(index, { role_name: event.target.value })
                        }
                        placeholder="e.g. VIP"
                        autoComplete="off"
                      />
                    </div>

                    <div className="admin-field">
                      <label className="admin-label" htmlFor={`role-limit-${index}`}>
                        Downloads / day
                      </label>
                      <input
                        id={`role-limit-${index}`}
                        className="admin-input"
                        type="number"
                        min={0}
                        value={row.daily_limit}
                        onChange={(event) =>
                          updateRow(index, { daily_limit: event.target.value })
                        }
                      />
                    </div>

                    <button
                      type="button"
                      className="admin-icon-button"
                      onClick={() => removeRow(index)}
                      title="Remove role limit"
                      aria-label="Remove role limit"
                    >
                      <svg
                        width="15"
                        height="15"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="2"
                        viewBox="0 0 24 24"
                      >
                        <polyline points="3 6 5 6 21 6" />
                        <path d="M19 6l-1 14a2 2 0 0 1-2 2H8a2 2 0 0 1-2-2L5 6" />
                        <path d="M10 11v6M14 11v6" />
                        <path d="M9 6V4a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2" />
                      </svg>
                    </button>
                  </div>
                ))}
              </div>
            )}

            <div className="admin-actions-row">
              <button type="submit" className="admin-button primary" disabled={saving}>
                {saving ? "Saving…" : "Save Discord settings"}
              </button>
            </div>
          </div>
        </form>
      )}
    </div>
  );
}

import { useCallback, useEffect, useState } from "react";
import {
  AdminAuthError,
  adminRequest,
  type AdminUser,
} from "./adminApi";

interface UserPageProps {
  onUnauthorized: () => void;
}

function formatDate(value: string | null): string {
  if (!value) return "—";

  const date = new Date(value);

  if (Number.isNaN(date.getTime())) return "—";

  return date.toLocaleString("en-US", {
    dateStyle: "medium",
    timeStyle: "short",
  });
}

function displayName(user: AdminUser): string {
  return user.global_name || user.username;
}

export default function UserPage({ onUnauthorized }: UserPageProps) {
  const [users, setUsers] = useState<AdminUser[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  const [resettingId, setResettingId] = useState<number | null>(null);

  const load = useCallback(async () => {
    setLoading(true);
    setError(null);

    try {
      setUsers(await adminRequest<AdminUser[]>("/users"));
    } catch (err) {
      if (err instanceof AdminAuthError) {
        onUnauthorized();
        return;
      }

      setError(err instanceof Error ? err.message : "Failed to load users.");
    } finally {
      setLoading(false);
    }
  }, [onUnauthorized]);

  useEffect(() => {
    void load();
  }, [load]);

  const handleReset = async (user: AdminUser) => {
    const name = displayName(user);

    if (!window.confirm(`Reset today's download limit for ${name}?`)) {
      return;
    }

    setResettingId(user.id);
    setError(null);
    setNotice(null);

    try {
      const result = await adminRequest<{ reset: number; user: AdminUser }>(
        `/users/${user.id}/reset-downloads`,
        { method: "POST" },
      );

      setUsers((current) =>
        current.map((item) => (item.id === user.id ? result.user : item)),
      );
      setNotice(
        `Reset ${result.reset} download record${result.reset === 1 ? "" : "s"} for ${name}.`,
      );
    } catch (err) {
      if (err instanceof AdminAuthError) {
        onUnauthorized();
        return;
      }

      setError(err instanceof Error ? err.message : "Failed to reset the user limit.");
    } finally {
      setResettingId(null);
    }
  };

  const query = search.trim().toLowerCase();
  const filteredUsers = query
    ? users.filter((user) =>
        [user.username, user.global_name ?? "", user.discord_id, ...user.role_names]
          .join(" ")
          .toLowerCase()
          .includes(query),
      )
    : users;

  return (
    <div className="admin-content">
      {error && <div className="admin-alert error">{error}</div>}
      {notice && <div className="admin-alert success">{notice}</div>}

      <div className="admin-card">
        <div className="admin-toolbar">
          <div>
            <div className="admin-card-title">Registered users</div>
            <p className="admin-card-subtitle">
              {users.length} user{users.length === 1 ? "" : "s"} registered through Discord.
              Reset a user&apos;s limit to clear today&apos;s download records. Server
              membership and roles are captured when the user logs in.
            </p>
          </div>

          <div className="admin-search">
            <svg
              width="15"
              height="15"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              viewBox="0 0 24 24"
            >
              <circle cx="11" cy="11" r="8" />
              <path d="m21 21-4.35-4.35" />
            </svg>
            <input
              className="admin-input"
              value={search}
              onChange={(event) => setSearch(event.target.value)}
              placeholder="Search username, Discord ID, or role…"
              autoComplete="off"
            />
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
      </div>

      <div className="admin-card">
        {loading && users.length === 0 ? (
          <div className="admin-loading">
            <span className="admin-spinner" />
            Loading users…
          </div>
        ) : filteredUsers.length === 0 ? (
          <div className="admin-empty">
            {users.length === 0
              ? "No users have registered yet."
              : "No users match your search."}
          </div>
        ) : (
          <div className="admin-table-wrap">
            <table className="admin-table">
              <thead>
                <tr>
                  <th>User</th>
                  <th>Discord ID</th>
                  <th>Role</th>
                  <th>Last login</th>
                  <th>Downloads today</th>
                  <th>Server</th>
                  <th>Action</th>
                </tr>
              </thead>
              <tbody>
                {filteredUsers.map((user) => {
                  const percent = user.daily_limit > 0
                    ? Math.min(100, (user.downloads_today / user.daily_limit) * 100)
                    : 100;
                  const isFull = user.downloads_remaining <= 0;

                  return (
                    <tr key={user.id}>
                      <td>
                        <div className="admin-user-cell">
                          {user.avatar_url ? (
                            <img
                              className="admin-avatar"
                              src={user.avatar_url}
                              alt={displayName(user)}
                            />
                          ) : (
                            <span className="admin-avatar fallback">
                              {displayName(user).charAt(0).toUpperCase()}
                            </span>
                          )}
                          <div>
                            <div className="admin-user-name">{displayName(user)}</div>
                            <div className="admin-user-handle">@{user.username}</div>
                          </div>
                        </div>
                      </td>
                      <td>
                        <span className="admin-mono">{user.discord_id}</span>
                      </td>
                      <td>
                        {user.role_names.length > 0 ? (
                          <div className="admin-role-list">
                            {user.role_names.map((role, index) => (
                              <span className="admin-role-chip" key={`${role}-${index}`}>
                                {role}
                              </span>
                            ))}
                          </div>
                        ) : (
                          <span className="admin-role-chip muted">No role</span>
                        )}
                      </td>
                      <td>{formatDate(user.last_login_at)}</td>
                      <td>
                        <span className="admin-limit-text">
                          {user.downloads_today}/{user.daily_limit} used
                        </span>
                        <div className="admin-progress">
                          <span
                            className={isFull ? "full" : ""}
                            style={{ width: `${percent}%` }}
                          />
                        </div>
                      </td>
                      <td>
                        <span className={`admin-badge ${user.in_guild ? "" : "bad"}`}>
                          <span className="admin-dot" />
                          {user.in_guild ? "In server" : "Not verified"}
                        </span>
                      </td>
                      <td>
                        <button
                          type="button"
                          className="admin-button danger"
                          onClick={() => void handleReset(user)}
                          disabled={resettingId === user.id}
                        >
                          {resettingId === user.id ? "Resetting…" : "Reset limit"}
                        </button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </div>
    </div>
  );
}

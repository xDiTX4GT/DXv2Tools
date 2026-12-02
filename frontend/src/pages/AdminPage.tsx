import { useCallback, useEffect, useState, type FormEvent } from "react";
import DashboardPage from "./admin/DashboardPage";
import UserPage from "./admin/UserPage";
import SourceSettings from "./admin/SourceSettings";
import DiscordSettings from "./admin/DiscordSettings";
import {
  adminLogin,
  getAdminKey,
  setAdminKey,
  validateAdminKey,
} from "./admin/adminApi";
import "./admin/admin.css";

type AdminTab = "dashboard" | "users" | "source" | "discord";

interface AdminTabMeta {
  id: AdminTab;
  label: string;
  title: string;
  description: string;
}

const TABS: AdminTabMeta[] = [
  {
    id: "dashboard",
    label: "Dashboard",
    title: "Dashboard",
    description: "Monitor users, downloads, and service health at a glance.",
  },
  {
    id: "users",
    label: "User",
    title: "Users",
    description: "Registered Discord users and their daily download limits.",
  },
  {
    id: "source",
    label: "Source Manifest Setting",
    title: "Source Manifest Setting",
    description: "Configure Hubcap and Ryuu credentials and inspect API usage.",
  },
  {
    id: "discord",
    label: "Discord Setting",
    title: "Discord Setting",
    description: "Set the Discord server and role-based daily download limits.",
  },
];

function TabIcon({ tab }: { tab: AdminTab }) {
  if (tab === "dashboard") {
    return (
      <svg width="17" height="17" fill="none" stroke="currentColor" strokeWidth="1.8" viewBox="0 0 24 24">
        <rect x="3" y="3" width="7" height="7" rx="1.5" />
        <rect x="14" y="3" width="7" height="7" rx="1.5" />
        <rect x="3" y="14" width="7" height="7" rx="1.5" />
        <rect x="14" y="14" width="7" height="7" rx="1.5" />
      </svg>
    );
  }

  if (tab === "users") {
    return (
      <svg width="17" height="17" fill="none" stroke="currentColor" strokeWidth="1.8" viewBox="0 0 24 24">
        <path d="M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2" />
        <circle cx="9" cy="7" r="4" />
        <path d="M23 21v-2a4 4 0 0 0-3-3.87" />
        <path d="M16 3.13a4 4 0 0 1 0 7.75" />
      </svg>
    );
  }

  if (tab === "source") {
    return (
      <svg width="17" height="17" fill="none" stroke="currentColor" strokeWidth="1.8" viewBox="0 0 24 24">
        <ellipse cx="12" cy="5" rx="9" ry="3" />
        <path d="M21 12c0 1.66-4 3-9 3s-9-1.34-9-3" />
        <path d="M3 5v14c0 1.66 4 3 9 3s9-1.34 9-3V5" />
      </svg>
    );
  }

  return (
    <svg width="17" height="17" viewBox="0 0 127.14 96.36" fill="currentColor" aria-hidden="true">
      <path d="M107.7,8.07A105.15,105.15,0,0,0,81.47,0a72.06,72.06,0,0,0-3.36,6.83A97.68,97.68,0,0,0,49,6.83,72.37,72.37,0,0,0,45.64,0,105.89,105.89,0,0,0,19.39,8.09C2.79,32.65-1.71,56.6.54,80.21h0A105.73,105.73,0,0,0,32.71,96.36,77.7,77.7,0,0,0,39.6,85.25a68.42,68.42,0,0,1-10.85-5.18c.91-.66,1.8-1.34,2.66-2a75.57,75.57,0,0,0,64.32,0c.87.71,1.76,1.39,2.66,2a68.68,68.68,0,0,1-10.87,5.19,77,77,0,0,0,6.89,11.1A105.25,105.25,0,0,0,126.6,80.22h0C129.24,52.84,122.09,29.11,107.7,8.07ZM42.45,65.69C36.18,65.69,31,60,31,53s5-12.74,11.43-12.74S54,46,53.89,53,48.84,65.69,42.45,65.69Zm42.24,0C78.41,65.69,73.25,60,73.25,53s5-12.74,11.44-12.74S96.23,46,96.12,53,91.08,65.69,84.69,65.69Z" />
    </svg>
  );
}

export default function AdminPage() {
  const [adminKeyState, setAdminKeyState] = useState<string | null>(null);
  const [checking, setChecking] = useState(true);
  const [activeTab, setActiveTab] = useState<AdminTab>("dashboard");
  const [username, setUsername] = useState("");
  const [password, setPassword] = useState("");
  const [loginError, setLoginError] = useState<string | null>(null);
  const [loginLoading, setLoginLoading] = useState(false);

  useEffect(() => {
    const storedKey = getAdminKey();

    if (!storedKey) {
      setChecking(false);
      return;
    }

    let cancelled = false;

    validateAdminKey(storedKey)
      .then((valid) => {
        if (cancelled) return;

        if (valid) {
          setAdminKeyState(storedKey);
        } else {
          setAdminKey(null);
          setLoginError("Your saved admin session is no longer valid. Please sign in again.");
        }
      })
      .catch(() => {
        if (cancelled) return;

        setAdminKey(null);
        setLoginError("Could not reach the admin API. Check that the backend is running.");
      })
      .finally(() => {
        if (!cancelled) {
          setChecking(false);
        }
      });

    return () => {
      cancelled = true;
    };
  }, []);

  const handleLogout = useCallback(() => {
    setAdminKey(null);
    setAdminKeyState(null);
    setActiveTab("dashboard");
    setPassword("");
    setLoginError(null);
  }, []);

  const handleLogin = async (event: FormEvent) => {
    event.preventDefault();
    setLoginLoading(true);
    setLoginError(null);

    try {
      const result = await adminLogin(username.trim(), password);
      setAdminKey(result.api_key);
      setAdminKeyState(result.api_key);
      setPassword("");
    } catch (err) {
      setLoginError(err instanceof Error ? err.message : "Failed to sign in.");
    } finally {
      setLoginLoading(false);
    }
  };

  if (checking) {
    return (
      <div className="admin-page admin-login-page">
        <div className="admin-loading">
          <span className="admin-spinner" />
          Checking admin session…
        </div>
      </div>
    );
  }

  if (!adminKeyState) {
    return (
      <div className="admin-page admin-login-page">
        <div className="admin-login-card">
          <div className="admin-login-brand">
            <img src="/img/icoditx.png" alt="DiTXTools logo" />
            <div>
              <strong>DiTXTools</strong>
              <span>Admin Panel</span>
            </div>
          </div>

          <h1>Sign in</h1>

          {loginError && <div className="admin-alert error">{loginError}</div>}

          <form className="admin-login-form" onSubmit={handleLogin}>
            <div className="admin-field">
              <label className="admin-label" htmlFor="admin-username">
                Username
              </label>
              <input
                id="admin-username"
                className="admin-input"
                value={username}
                onChange={(event) => setUsername(event.target.value)}
                autoComplete="username"
                required
              />
            </div>

            <div className="admin-field">
              <label className="admin-label" htmlFor="admin-password">
                Password
              </label>
              <input
                id="admin-password"
                className="admin-input"
                type="password"
                value={password}
                onChange={(event) => setPassword(event.target.value)}
                autoComplete="current-password"
                required
              />
            </div>

            <button
              type="submit"
              className="admin-button primary"
              disabled={loginLoading}
            >
              {loginLoading ? "Signing in…" : "Sign in"}
            </button>
          </form>

          <a className="admin-login-back" href="/">
            ← Back to site
          </a>
        </div>
      </div>
    );
  }

  const activeMeta = TABS.find((tab) => tab.id === activeTab) ?? TABS[0];

  return (
    <div className="admin-page admin-shell">
      <aside className="admin-sidebar">
        <a className="admin-brand" href="/">
          <img src="/img/icoditx.png" alt="DiTXTools logo" />
          <span className="admin-brand-title">
            <strong>DiTXTools</strong>
            <span>Admin Panel</span>
          </span>
        </a>

        <nav className="admin-nav">
          {TABS.map((tab) => (
            <button
              key={tab.id}
              type="button"
              className={`admin-nav-item ${activeTab === tab.id ? "active" : ""}`}
              onClick={() => setActiveTab(tab.id)}
            >
              <TabIcon tab={tab.id} />
              {tab.label}
            </button>
          ))}
        </nav>

        <div className="admin-sidebar-footer">
          <span>Signed in with admin credentials.</span>
          <button type="button" className="admin-button danger" onClick={handleLogout}>
            Sign out
          </button>
        </div>
      </aside>

      <main className="admin-main">
        <header className="admin-topbar">
          <div>
            <h1>{activeMeta.title}</h1>
            <p>{activeMeta.description}</p>
          </div>

          <div className="admin-topbar-actions">
            <a className="admin-button ghost" href="/">
              Back to site
            </a>
            <button type="button" className="admin-button danger" onClick={handleLogout}>
              Sign out
            </button>
          </div>
        </header>

        {activeTab === "dashboard" && (
          <DashboardPage onUnauthorized={handleLogout} />
        )}
        {activeTab === "users" && <UserPage onUnauthorized={handleLogout} />}
        {activeTab === "source" && (
          <SourceSettings onUnauthorized={handleLogout} />
        )}
        {activeTab === "discord" && (
          <DiscordSettings onUnauthorized={handleLogout} />
        )}
      </main>
    </div>
  );
}

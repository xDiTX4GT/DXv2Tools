import { API_URL } from "../../config";

const ADMIN_KEY_STORAGE = "ditx_admin_key";

export class AdminAuthError extends Error {
  constructor() {
    super("Your admin session has expired. Please sign in again.");
    this.name = "AdminAuthError";
  }
}

export interface DashboardData {
  total_users: number;
  downloads_today: number;
  unique_games_today: number;
  total_downloads: number;
  health: {
    status: string;
    backend: string;
    database: string;
  };
  generated_at: string;
}

export interface AdminUser {
  id: number;
  discord_id: string;
  username: string;
  global_name: string | null;
  avatar_url: string | null;
  roles: string[];
  role_names: string[];
  in_guild: boolean;
  downloads_today: number;
  daily_limit: number;
  downloads_remaining: number;
  last_login_at: string | null;
}

export interface SourceSettings {
  hubcap_api_key: string;
  hubcap_cookie: string;
  ryuu_cookie: string;
}

export interface HubcapUsage {
  api_key_usage_count?: number;
  api_key_expires_at?: string | null;
  daily_usage?: number;
  daily_limit?: number;
  role_daily_limit?: number;
  custom_api_limit?: number | null;
  using_custom_api_limit?: boolean;
  auto_update_enabled?: boolean;
  can_make_requests?: boolean;
  timestamp?: string;
}

export interface RyuuUsage {
  count: number;
  limit: number;
  remaining: number;
  reset_in_seconds: number;
}

export interface DiscordRoleLimit {
  role_id: string;
  role_name: string;
  daily_limit: number;
}

export interface DiscordSettings {
  guild_id: string;
  default_daily_limit: number;
  role_limits: DiscordRoleLimit[];
}

export interface AdminLoginResult {
  api_key: string;
  username: string;
}

export function getAdminKey(): string | null {
  try {
    return localStorage.getItem(ADMIN_KEY_STORAGE);
  } catch {
    return null;
  }
}

export function setAdminKey(key: string | null) {
  try {
    if (key) {
      localStorage.setItem(ADMIN_KEY_STORAGE, key);
    } else {
      localStorage.removeItem(ADMIN_KEY_STORAGE);
    }
  } catch {
    // localStorage can be unavailable in private mode.
  }
}

async function readErrorMessage(res: Response): Promise<string> {
  const text = await res.text();

  try {
    const parsed = JSON.parse(text);
    if (typeof parsed?.detail === "string") return parsed.detail;
    if (parsed?.detail) return JSON.stringify(parsed.detail);
    if (typeof parsed?.message === "string") return parsed.message;
  } catch {
    // Fall through to the raw response text.
  }

  return text || `HTTP ${res.status}`;
}

interface AdminRequestOptions {
  method?: "GET" | "POST" | "PUT";
  body?: unknown;
  key?: string | null;
}

export async function adminRequest<T>(
  path: string,
  options: AdminRequestOptions = {},
): Promise<T> {
  const key = options.key ?? getAdminKey();
  const headers: Record<string, string> = {
    "x-api-key": key ?? "",
  };

  if (options.body !== undefined) {
    headers["Content-Type"] = "application/json";
  }

  const res = await fetch(`${API_URL}/api/admin${path}`, {
    method: options.method ?? "GET",
    headers,
    body: options.body !== undefined ? JSON.stringify(options.body) : undefined,
  });

  if (res.status === 401) {
    throw new AdminAuthError();
  }

  if (!res.ok) {
    throw new Error(await readErrorMessage(res));
  }

  return (await res.json()) as T;
}

export async function adminLogin(
  username: string,
  password: string,
): Promise<AdminLoginResult> {
  const res = await fetch(`${API_URL}/api/admin/login`, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    body: JSON.stringify({ username, password }),
  });

  if (!res.ok) {
    throw new Error(await readErrorMessage(res));
  }

  return (await res.json()) as AdminLoginResult;
}

export async function validateAdminKey(key: string): Promise<boolean> {
  try {
    await adminRequest<DashboardData>("/dashboard", { key });
    return true;
  } catch (err) {
    if (err instanceof AdminAuthError) {
      return false;
    }

    throw err;
  }
}

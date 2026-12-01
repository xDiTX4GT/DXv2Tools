import { API_URL } from "./config";

export interface AuthUser {
  discord_id: string;
  username: string;
  global_name?: string | null;
  avatar_url?: string | null;
  downloads_today: number;
  daily_limit: number;
  downloads_remaining: number;
}

export interface AuthState {
  token: string | null;
  user: AuthUser | null;
  loading: boolean;
}

const TOKEN_KEY = "ditx_auth_token";

function readToken(): string | null {
  try {
    return localStorage.getItem(TOKEN_KEY);
  } catch {
    return null;
  }
}

let state: AuthState = {
  token: readToken(),
  user: null,
  loading: false,
};

const listeners = new Set<() => void>();

function emit() {
  listeners.forEach((listener) => listener());
}

function update(partial: Partial<AuthState>) {
  state = { ...state, ...partial };
  emit();
}

export function subscribeAuth(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function getAuthState(): AuthState {
  return state;
}

export function getToken(): string | null {
  return state.token;
}

export function setToken(token: string | null) {
  try {
    if (token) {
      localStorage.setItem(TOKEN_KEY, token);
    } else {
      localStorage.removeItem(TOKEN_KEY);
    }
  } catch {
    // localStorage can be unavailable (private mode); keep token in memory only.
  }
  update({ token });
}

export function startDiscordLogin() {
  window.location.href = `${API_URL}/api/auth/discord/login`;
}

export function clearAuth() {
  setToken(null);
  update({ user: null, loading: false });
}

export async function refreshUser(): Promise<void> {
  if (!state.token) {
    if (state.user) {
      update({ user: null });
    }
    return;
  }

  update({ loading: true });

  try {
    const res = await fetch(`${API_URL}/api/auth/me`, {
      headers: { Authorization: `Bearer ${state.token}` },
    });

    if (res.status === 401) {
      clearAuth();
      return;
    }

    if (!res.ok) {
      update({ loading: false });
      return;
    }

    const user = (await res.json()) as AuthUser;
    update({ user, loading: false });
  } catch {
    update({ loading: false });
  }
}

export async function logout() {
  const token = state.token;
  clearAuth();

  if (!token) return;

  try {
    await fetch(`${API_URL}/api/auth/logout`, {
      method: "POST",
      headers: { Authorization: `Bearer ${token}` },
    });
  } catch {
    // Session is already cleared locally.
  }
}

function readHashParams(): URLSearchParams {
  const hash = window.location.hash.startsWith("#")
    ? window.location.hash.slice(1)
    : window.location.hash;
  return new URLSearchParams(hash);
}

export function isAuthCallbackLocation(): boolean {
  if (window.location.pathname === "/auth/callback") {
    return true;
  }

  return readHashParams().get("auth_callback") === "1";
}

export function consumeAuthCallback(): string | null {
  const params = readHashParams();
  const token = params.get("token");
  const error = params.get("error");

  if (token) {
    setToken(token);
  }

  return error;
}

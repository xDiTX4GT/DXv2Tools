import { useState, useRef, useCallback, useEffect, useSyncExternalStore } from 'react';
import { API_URL } from "../config";
import {
  getAuthState,
  subscribeAuth,
  getToken,
  refreshUser,
  startDiscordLogin,
} from "../auth";

const STEAM_API = '/steam-api';

export function formatUtcTimestamp(timestamp: string): string {
  const date = new Date(
    /(?:Z|[+-]\d{2}:\d{2})$/.test(timestamp)
      ? timestamp
      : `${timestamp}Z`
  );

  const datePart = new Intl.DateTimeFormat("en-US", {
    month: "short",
    day: "numeric",
    year: "numeric",
  }).format(date);

  const timePart = new Intl.DateTimeFormat("en-US", {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  }).format(date);

  return `${datePart} ${timePart}`;
}

type ManifestSource = 'hubcap' | 'ManifestHub2' | 'ryuu';

interface SteamStoreSearchItem {
  type?: string;
  name?: string;
  id?: number | string;
}

interface SteamStoreSearchResponse {
  items?: SteamStoreSearchItem[];
}

interface SteamAppDetails {
  name?: string;
  header_image?: string;
  release_date?: { date?: string };
  genres?: { description: string }[];
}

interface SteamAppDetailsResponse {
  [appId: string]: { success?: boolean; data?: SteamAppDetails };
}

interface StatusResult {
  status?: string;
  exists?: boolean;
  available?: boolean;
  update_in_progress?: boolean;
  updating?: boolean;
  update_needed?: boolean;
  file_size?: number;
  size?: number;
  file_modified?: string;
  modified_time?: string;
  last_modified?: string;
  updated_at?: string;
}

interface SteamResult {
  headerImage?: string;
  header_image?: string;
  name?: string;
  releaseDate?: string;
  genres?: string[];
}

interface DetailState {
  name: string;
  appId: string;
  bannerUrl: string | null;
  status: 'loading' | 'ok' | 'missing' | 'updating';
  statusText: string;
  size: string;
  modified: string;
  release: string;
  genres: string[];
  canDownload: boolean;
}

function formatBytes(b: number): string {
  if (b < 1024) return b + ' B';
  if (b < 1024 ** 2) return (b / 1024).toFixed(1) + ' KB';
  if (b < 1024 ** 3) return (b / 1024 ** 2).toFixed(2) + ' MB';
  return (b / 1024 ** 3).toFixed(2) + ' GB';
}

function escHtml(str: string): string {
  return str.replace(/&/g, '&').replace(/</g, '<').replace(/>/g, '>').replace(/"/g, '"');
}

function sanitizeFileNamePart(name: string): string {
  return name
    .normalize('NFC')
    .replace(/\p{Cc}/gu, ' ')
    .replace(/[<>:"/\\|?*]/g, '')
    .replace(/\s+/g, ' ')
    .trim()
    .replace(/[. ]+$/g, '')
    .slice(0, 150)
    .trim();
}

function buildManifestFilename(appId: string, gameName: string): string {
  const safeName = sanitizeFileNamePart(gameName);
  return safeName ? `${appId}_${safeName}.zip` : `${appId}.zip`;
}

function unavailableManifestMessage(currentSource: ManifestSource): string {
  switch (currentSource) {
    case 'ManifestHub2':
      return 'Manifest not available from WoWo. Try another source; Ex: Jeffrey.';
    case 'ryuu':
      return 'Manifest not available from Jarwis. Try another source; Ex: Jeffrey.';
    case 'hubcap':
    default:
      return 'Manifest not available from Jeffrey. Try another source; Ex: WoWo.';
  }
}

async function extractErrorMessage(res: Response): Promise<string> {
  const text = await res.text();
  try {
    const parsed = JSON.parse(text);
    if (typeof parsed?.detail === 'string') return parsed.detail;
    if (typeof parsed?.message === 'string') return parsed.message;
  } catch {
  }
  return text || `HTTP ${res.status}`;
}

async function fetchSteamDetails(appId: string): Promise<SteamResult> {
  const res = await fetch(
    `${STEAM_API}/appdetails?appids=${encodeURIComponent(appId)}&cc=us&l=en`
  );
  if (!res.ok) throw new Error(`HTTP ${res.status}`);

  const data: SteamAppDetailsResponse = await res.json();
  const entry = data[appId];
  if (!entry?.success || !entry.data) throw new Error('Game not found on Steam');

  const details = entry.data;
  return {
    name: details.name,
    headerImage: details.header_image,
    releaseDate: details.release_date?.date,
    genres: (details.genres ?? []).map(g => g.description),
  };
}

const manifestCache: Partial<{
  query: string;
  source: ManifestSource;
  dropdownOpen: boolean;
  dropdownItems: { name: string; id: string }[];
  dropdownMsg: string;
  detail: DetailState | null;
  dlStatus: string;
  dlLoading: boolean;
}> = {};

export default function ManifestPage() {
  const [query, setQuery] = useState(() => manifestCache.query ?? '');
  const [source, setSource] = useState<ManifestSource>(() => manifestCache.source ?? 'ManifestHub2');
  const [dropdownOpen, setDropdownOpen] = useState(() => manifestCache.dropdownOpen ?? false);
  const [dropdownItems, setDropdownItems] = useState<{ name: string; id: string }[]>(() => manifestCache.dropdownItems ?? []);
  const [dropdownMsg, setDropdownMsg] = useState(() => manifestCache.dropdownMsg ?? '');
  const [loading, setLoading] = useState(false);
  const [detail, setDetail] = useState<DetailState | null>(() => manifestCache.detail ?? null);
  const [dlStatus, setDlStatus] = useState(() => manifestCache.dlStatus ?? '');
  const [dlLoading, setDlLoading] = useState(() => manifestCache.dlLoading ?? false);

  const auth = useSyncExternalStore(subscribeAuth, getAuthState);
  const user = auth.user;

  const stateRef = useRef(manifestCache);
  const searchRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!dropdownOpen) return;

    const handleClickOutside = (event: MouseEvent) => {
      if (searchRef.current && !searchRef.current.contains(event.target as Node)) {
        setDropdownOpen(false);
      }
    };

    document.addEventListener('mousedown', handleClickOutside);
    return () => document.removeEventListener('mousedown', handleClickOutside);
  }, [dropdownOpen]);

  useEffect(() => {
    stateRef.current = { query, source, dropdownOpen, dropdownItems, dropdownMsg, detail, dlStatus, dlLoading };
  });

  useEffect(() => {
    return () => {
      Object.assign(manifestCache, stateRef.current);
    };
  }, []);

  const doSearch = useCallback(async (q: string) => {
    setLoading(true);
    setDropdownOpen(true);
    setDropdownMsg('Searching…');
    setDropdownItems([]);
    try {
      const isNumeric = /^\d+$/.test(q);

      const storeRequest = fetch(
        `${STEAM_API}/storesearch/?term=${encodeURIComponent(q)}&l=english&cc=US`
      ).then(res => {
        if (!res.ok) throw new Error(`HTTP ${res.status}`);
        return res.json() as Promise<SteamStoreSearchResponse>;
      });

      const appRequest = isNumeric
        ? fetch(
            `${STEAM_API}/appdetails?appids=${encodeURIComponent(q)}&cc=us&l=en`
          ).then(res => {
            if (!res.ok) throw new Error(`HTTP ${res.status}`);
            return res.json() as Promise<SteamAppDetailsResponse>;
          })
        : Promise.resolve(null);

      const [storeResult, appResult] = await Promise.allSettled([storeRequest, appRequest]);

      if (storeResult.status === 'rejected' && appResult.status === 'rejected') {
        throw storeResult.reason;
      }

      const games: { name: string; id: string }[] = [];

      if (appResult.status === 'fulfilled' && appResult.value) {
        const entry = appResult.value[q];
        if (entry?.success && entry.data?.name) {
          games.push({ name: entry.data.name, id: q });
        }
      }

      if (storeResult.status === 'fulfilled') {
        games.push(
          ...(storeResult.value.items ?? [])
            .filter(item => item.type === 'app' && item.name != null && item.id != null)
            .map(item => ({ name: item.name as string, id: String(item.id) }))
        );
      }

      const uniqueGames = games
        .filter((game, index) => games.findIndex(g => g.id === game.id) === index)
        .slice(0, 8);

      if (!uniqueGames.length) {
        setDropdownMsg('No games found.');
      } else {
        setDropdownItems(uniqueGames);
        setDropdownMsg('');
      }
    } catch (err: any) {
      setDropdownMsg(`Error: ${err.message}`);
    } finally {
      setLoading(false);
    }
  }, []);

  const handleInput = (e: React.ChangeEvent<HTMLInputElement>) => {
    setQuery(e.target.value);
    setDropdownOpen(false);
  };

  const runSearch = () => {
    const q = query.trim();

    if (q.length < 3) {
      setDropdownOpen(true);
      setDropdownItems([]);
      setDropdownMsg('Type at least 3 characters to search.');
      return;
    }

    doSearch(q);
  };

  const selectGame = async (appId: string, name: string) => {
    setQuery(name);
    setDropdownOpen(false);
    setDlStatus('');
    setDlLoading(false);
    setDetail({
      name, appId,
      bannerUrl: null,
      status: 'loading', statusText: 'Loading…',
      size: '…', modified: '…', release: '…', genres: [],
      canDownload: false,
    });
    setLoading(true);

    const [statusRes, steamRes] = await Promise.allSettled([
      fetch(`${API_URL}/api/status/${appId}`).then(r => r.ok ? r.json() as Promise<StatusResult> : Promise.reject(`HTTP ${r.status}`)),
      fetchSteamDetails(appId),
    ]);

    let bannerUrl: string | null = null;
    let canonicalName = name;
    let release = 'N/A';
    let genres: string[] = [];

    if (steamRes.status === 'fulfilled') {
      const s = steamRes.value;
      bannerUrl = s.headerImage ?? s.header_image ?? null;
      if (s.name) canonicalName = s.name;
      if (s.releaseDate) release = s.releaseDate;
      genres = s.genres ?? [];
    }

    let status: DetailState['status'] = 'ok';
    let statusText = 'Available';
    let size = 'N/A';
    let modified = 'N/A';
    let canDownload = false;

    if (statusRes.status === 'fulfilled') {
      const s = statusRes.value;
      const notFound = (s.status ?? '').toLowerCase() === 'not_found';
      const exists = notFound ? false : (s.exists ?? s.available ?? true);
      const updating = s.update_in_progress ?? s.updating ?? false;
      const needsUpd = s.update_needed ?? false;
      if (!exists) { status = 'missing'; statusText = 'Not available'; }
      else if (updating) { status = 'updating'; statusText = 'Updating…'; }
      else if (needsUpd) { status = 'updating'; statusText = 'Update needed'; }
      const bytes = s.file_size ?? s.size ?? null;
      size = bytes != null ? formatBytes(bytes) : 'N/A';
      const mod = s.file_modified ?? s.modified_time ?? s.last_modified ?? s.updated_at ?? null;
      modified = mod ? formatUtcTimestamp(mod) : "N/A";
      if (exists) canDownload = true;
    } else {
      status = 'missing';
      statusText = 'Error fetching status';
      canDownload = true;
    }

    setDetail({ name: canonicalName, appId, bannerUrl, status, statusText, size, modified, release, genres, canDownload });
    setLoading(false);
  };

  const handleDownload = async () => {
    if (!detail) return;

    if (!user) {
      startDiscordLogin();
      return;
    }

    if (user.downloads_remaining <= 0) {
      setDlStatus(`✗ Daily download limit reached (${user.daily_limit}/day). Try again tomorrow.`);
      return;
    }

    setDlLoading(true);
    setDlStatus(SOURCE_INFO[source].requestText);

    const requestUrl = `${API_URL}/api/manifest/${encodeURIComponent(detail.appId)}?source=${encodeURIComponent(source)}`;
    const token = getToken();

    const attemptDownload = async (): Promise<{ blob: Blob; filename: string } | null> => {
      const res = await fetch(
        requestUrl,
        token ? { headers: { Authorization: `Bearer ${token}` } } : undefined,
      );

      if (res.status === 401) {
        setDlStatus('✗ Please login with Discord to download manifests.');
        return null;
      }

      if (res.status === 403) {
        setDlStatus(`✗ ${await extractErrorMessage(res)}`);
        return null;
      }

      if (res.status === 429) {
        setDlStatus(`✗ Daily download limit reached (${user.daily_limit}/day). Try again tomorrow.`);
        refreshUser();
        return null;
      }

      if (!res.ok) {
        const text = await extractErrorMessage(res);
        const lower = text.toLowerCase();

        if (
          lower.includes('manifest not found') ||
          lower.includes('failed to download manifest') ||
          lower.includes('failed to reach')
        ) {
          setDlStatus(`✗ ${unavailableManifestMessage(source)}`);
          return null;
        }

        throw new Error(`HTTP ${res.status} — ${text.slice(0, 120)}`);
      }

      const blob = await res.blob();
      return { blob, filename: buildManifestFilename(detail.appId, detail.name) };
    };

    const isNetworkError = (err: unknown): boolean => {
      if (err instanceof TypeError) return true;

      const message = String((err as { message?: string } | null)?.message ?? '').toLowerCase();
      return message.includes('failed to fetch') || message.includes('network');
    };

    try {
      let result: { blob: Blob; filename: string } | null;

      try {
        result = await attemptDownload();
      } catch (err) {
        if (!isNetworkError(err)) throw err;

        setDlStatus(SOURCE_INFO[source].requestText);
        result = await attemptDownload();
      }

      if (!result) return;

      const url = URL.createObjectURL(result.blob);
      const anchor = document.createElement('a');
      anchor.href = url;
      anchor.download = result.filename;
      document.body.appendChild(anchor);
      anchor.click();
      anchor.remove();
      setTimeout(() => URL.revokeObjectURL(url), 1000);

      setDlStatus(`✓ Download started: ${result.filename}`);
      refreshUser();
    } catch (err: any) {
      const message = String(err?.message ?? 'Unknown error');
      setDlStatus(
        isNetworkError(err)
          ? '✗ Koneksi terputus saat mengunduh. Silakan coba lagi.'
          : `✗ ${message}`,
      );
    } finally {
      setDlLoading(false);
    }
  };

  const SOURCE_INFO = {
  hubcap: {
    name: 'Jeffrey',
    description:
      'Jeffrey is a source manifest with 99.9% Game & DLC availability.',
    requestText: 'Requesting manifest from Jeffrey…',
  },
  ryuu: {
    name: 'Jarwis',
    description:
      'Jarwis is a free manifest source that provides the latest game updates and DLC, but not as complete as Jeffrey.',
    requestText: 'Requesting manifest from Jarwis…',
  },
  ManifestHub2: {
    name: 'WoWo',
    description:
      'WoWo is a free manifest source.',
    requestText: 'Requesting manifest from WoWo…',
  },
} as const;

  const statusColors: Record<string, string> = { ok: '#22C55E', missing: '#EF4444', updating: '#eab308', loading: '#9CA3AF' };
  const statusBg: Record<string, string> = { ok: 'rgba(34,197,94,0.1)', missing: 'rgba(239,68,68,0.1)', updating: 'rgba(234,179,8,0.1)', loading: 'rgba(156,163,175,0.1)' };

  const outOfQuota = !!user && user.downloads_remaining <= 0;
  const canDownloadNow = !!detail && detail.canDownload && !dlLoading && !outOfQuota;

  return (
    <div style={{
      paddingTop: 64,
      minHeight: '100vh',
      display: 'flex',
      flexDirection: 'column',
    }}>
      <div style={{
        width: '100%',
        padding: '30px 24px 0px',
        textAlign: 'center',
      }}>
        
        <h1 style={{ fontSize: 'clamp(24px, 4vw, 36px)', fontWeight: 700, color: '#FFFFFF', letterSpacing: '-0.02em', marginBottom: 10 }}>
          Find & download Steam manifests
        </h1>
        <p style={{ fontSize: 15, color: '#9CA3AF', maxWidth: 480, margin: '0 auto' }}>
          Search by game title or App ID to download manifest files.
        </p>
      </div>

      <div style={{ width: '100%', maxWidth: 600, margin: '0 auto', padding: '48px 24px 80px' }}>
        <div style={{
          marginBottom: 20,
          padding: 16,
          borderRadius: 14,
          background: 'rgba(17,24,39,0.55)',
          border: '1px solid rgba(42,45,62,0.8)',
        }}>
          <div style={{ fontSize: 10, fontWeight: 600, letterSpacing: '0.08em', textTransform: 'uppercase', color: '#9CA3AF', marginBottom: 10 }}>
            Download Source
          </div>
          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(2, minmax(0, 1fr))', gap: 10 }}>
            {([
              {
                value: 'ManifestHub2' as const,
                title: 'WoWo',
                subtitle: 'Alternative',
              },
              {
                value: 'ryuu' as const,
                title: 'Jarwis',
                subtitle: 'Good',
              },
              {
                value: 'hubcap' as const,
                title: 'Jeffrey',
                subtitle: 'The Goat',
              },
            ]).map(option => {
              const active = source === option.value;
              const baseCardStyle = {
                textAlign: 'left' as const,
                padding: '14px 14px 13px',
                borderRadius: 12,
                border: active ? '1.5px solid rgba(168,85,247,0.55)' : '1px solid rgba(42,45,62,0.85)',
                background: active ? 'rgba(168,85,247,0.12)' : 'rgba(15,15,19,0.55)',
                color: '#FAFAFA',
                transition: 'all 0.15s ease',
              };

              const sourceBody = (
                <>
                  <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between', gap: 12 }}>
                    <span style={{ fontSize: 14, fontWeight: 700 }}>{option.title}</span>
                    <span style={{
                      width: 12,
                      height: 12,
                      borderRadius: '50%',
                      border: active ? '4px solid #A855F7' : '1.5px solid rgba(156,163,175,0.6)',
                      background: active ? '#fff' : 'transparent',
                      flexShrink: 0,
                    }} />
                  </div>
                  <div style={{ fontSize: 12, color: '#9CA3AF', marginTop: 6, lineHeight: 1.4 }}>
                    {option.subtitle}
                  </div>
                </>
              );

              return (
                <button
                  key={option.value}
                  type="button"
                  onClick={() => setSource(option.value)}
                  style={baseCardStyle}
                >
                  {sourceBody}
                </button>
              );
            })}
          </div>
          <p style={{ marginTop: 10, fontSize: 12, color: '#9CA3AF', lineHeight: 1.6 }}>
            {SOURCE_INFO[source].description}
          </p>
        </div>

        <div ref={searchRef} style={{ position: 'relative', marginBottom: 24 }}>
          <div style={{ display: 'flex', gap: 10, alignItems: 'stretch' }}>
            <div style={{ position: 'relative', flex: 1 }}>
              <svg
                style={{ position: 'absolute', left: 16, top: '50%', transform: 'translateY(-50%)', color: '#9CA3AF', pointerEvents: 'none' }}
                width="16" height="16" fill="none" stroke="currentColor" strokeWidth="2" viewBox="0 0 24 24"
              >
                <circle cx="11" cy="11" r="8"/><path d="m21 21-4.35-4.35"/>
              </svg>
              <input
                type="text"
                value={query}
                onChange={handleInput}
                onKeyDown={e => {
                  if (e.key === 'Enter') {
                    e.preventDefault();
                    runSearch();
                  }
                }}
                onFocus={() => query.length >= 3 && dropdownItems.length > 0 && setDropdownOpen(true)}
                placeholder="Search by game title or App ID…"
                autoComplete="off"
                style={{
                  width: '100%',
                  background: 'rgba(26,29,39,0.8)',
                  border: '1.5px solid rgba(42,45,62,0.8)',
                  borderRadius: 12,
                  padding: '15px 16px 15px 46px',
                  fontSize: 15, color: '#FAFAFA',
                  outline: 'none',
                  transition: 'border-color 0.2s',
                }}
                onFocusCapture={e => (e.currentTarget.style.borderColor = '#A855F7')}
                onBlurCapture={e => (e.currentTarget.style.borderColor = 'rgba(42,45,62,0.8)')}
              />
            </div>

            <button
              type="button"
              onClick={runSearch}
              disabled={loading}
              style={{
                flexShrink: 0,
                display: 'flex',
                alignItems: 'center',
                justifyContent: 'center',
                gap: 8,
                border: 'none',
                borderRadius: 12,
                padding: '0 22px',
                fontSize: 14,
                fontWeight: 600,
                whiteSpace: 'nowrap',
                color: '#fff',
                background: loading ? 'rgba(168,85,247,0.4)' : '#A855F7',
                cursor: loading ? 'not-allowed' : 'pointer',
                boxShadow: loading ? 'none' : '0 4px 20px rgba(168,85,247,0.3)',
                transition: 'background 0.15s ease',
              }}
              onMouseEnter={e => { if (!loading) e.currentTarget.style.background = '#9333EA'; }}
              onMouseLeave={e => { if (!loading) e.currentTarget.style.background = '#A855F7'; }}
            >
              <svg width="16" height="16" fill="none" stroke="currentColor" strokeWidth="2.2" viewBox="0 0 24 24">
                <circle cx="11" cy="11" r="8"/><path d="m21 21-4.35-4.35"/>
              </svg>
            </button>
          </div>

          {loading && (
            <div style={{
              height: 2, background: 'rgba(42,45,62,0.6)',
              borderRadius: 2, overflow: 'hidden', marginTop: 6,
            }}>
              <div style={{
                height: '100%', width: '40%',
                background: 'linear-gradient(90deg, transparent, #A855F7, transparent)',
                animation: 'shimmer 1s ease-in-out infinite',
              }} />
              <style>{`@keyframes shimmer { 0% { transform: translateX(-250%); } 100% { transform: translateX(400%); } }`}</style>
            </div>
          )}

          {dropdownOpen && (
            <div style={{
              position: 'absolute', top: 'calc(100% + 8px)', left: 0, right: 0,
              background: '#1a1d27',
              border: '1.5px solid rgba(42,45,62,0.9)',
              borderRadius: 12,
              overflow: 'hidden',
              zIndex: 100,
              boxShadow: '0 16px 48px rgba(0,0,0,0.6)',
              maxHeight: 320, overflowY: 'auto',
            }}>
              {dropdownMsg ? (
                <div style={{ padding: 16, textAlign: 'center', fontSize: 13, color: '#9CA3AF' }}>{dropdownMsg}</div>
              ) : (
                dropdownItems.map(item => (
                  <button
                    key={item.id}
                    onMouseDown={() => selectGame(item.id, item.name)}
                    style={{
                      display: 'flex', alignItems: 'center', justifyContent: 'space-between',
                      width: '100%', padding: '12px 16px',
                      background: 'none', border: 'none',
                      borderBottom: '1px solid rgba(42,45,62,0.4)',
                      cursor: 'pointer',
                      transition: 'background 0.12s',
                      textAlign: 'left',
                    }}
                    onMouseEnter={e => (e.currentTarget.style.background = 'rgba(168,85,247,0.08)')}
                    onMouseLeave={e => (e.currentTarget.style.background = 'none')}
                  >
                    <span style={{ fontSize: 14, fontWeight: 500, color: '#FAFAFA' }}>{item.name}</span>
                    <span style={{ fontSize: 11, color: '#9CA3AF', fontFamily: 'monospace', flexShrink: 0 }}>{item.id}</span>
                  </button>
                ))
              )}
            </div>
          )}
        </div>

        {detail && (
          <div style={{
            background: 'rgba(17,24,39,0.7)',
            border: '1.5px solid rgba(42,45,62,0.8)',
            borderRadius: 16,
            overflow: 'hidden',
            animation: 'fadeUp 0.2s ease',
          }}>
            <style>{`@keyframes fadeUp { from { opacity: 0; transform: translateY(8px); } to { opacity: 1; transform: translateY(0); } }`}</style>

            {detail.bannerUrl ? (
              <img
                src={detail.bannerUrl}
                alt={escHtml(detail.name)}
                loading="lazy"
                style={{ width: '100%', aspectRatio: '460/215', objectFit: 'cover', display: 'block' }}
              />
            ) : (
              <div style={{
                width: '100%', aspectRatio: '460/215',
                background: 'linear-gradient(135deg, #1e2130, #2a2d3e)',
                display: 'flex', alignItems: 'center', justifyContent: 'center',
                color: '#9CA3AF', fontSize: 13,
              }}>
                {loading ? 'Loading image…' : 'No image available'}
              </div>
            )}

            <div style={{
              padding: '20px 24px 16px',
              borderBottom: '1px solid rgba(42,45,62,0.5)',
              display: 'flex', alignItems: 'flex-start', justifyContent: 'space-between', gap: 12,
            }}>
              <h2 style={{ fontSize: 18, fontWeight: 700, color: '#FFFFFF' }}>{detail.name}</h2>
              <span style={{
                fontFamily: 'monospace', fontSize: 11, fontWeight: 500,
                background: 'rgba(168,85,247,0.12)',
                color: '#C084FC',
                border: '1px solid rgba(168,85,247,0.25)',
                padding: '3px 8px', borderRadius: 5,
                whiteSpace: 'nowrap', flexShrink: 0,
              }}>
                App ID: {detail.appId}
              </span>
            </div>

            <div style={{
              padding: '20px 24px',
              display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 16,
            }}>
              {[
                {
                  label: 'Status',
                  val: (
                    <span style={{
                      display: 'inline-flex', alignItems: 'center', gap: 6,
                      fontSize: 12, fontWeight: 500,
                      background: statusBg[detail.status],
                      color: statusColors[detail.status],
                      padding: '3px 10px', borderRadius: 999,
                    }}>
                      <span style={{ width: 6, height: 6, borderRadius: '50%', background: statusColors[detail.status], display: 'inline-block' }} />
                      {detail.statusText}
                    </span>
                  ),
                },
                { label: 'Release Date', val: <span style={{ fontFamily: 'monospace', fontSize: 13, color: '#FAFAFA' }}>{detail.release}</span> },
                { label: 'File Size', val: <span style={{ fontFamily: 'monospace', fontSize: 13, color: '#FAFAFA' }}>{detail.size}</span> },
                { label: 'Last Updated', val: <span style={{ fontFamily: 'monospace', fontSize: 13, color: '#FAFAFA' }}>{detail.modified}</span> },
              ].map(({ label, val }) => (
                <div key={label}>
                  <div style={{ fontSize: 10, fontWeight: 600, letterSpacing: '0.08em', textTransform: 'uppercase', color: '#9CA3AF', marginBottom: 6 }}>{label}</div>
                  {val}
                </div>
              ))}

              {detail.genres.length > 0 && (
                <div style={{ gridColumn: '1 / -1' }}>
                  <div style={{ fontSize: 10, fontWeight: 600, letterSpacing: '0.08em', textTransform: 'uppercase', color: '#9CA3AF', marginBottom: 8 }}>Genres</div>
                  <div style={{ display: 'flex', flexWrap: 'wrap', gap: 6 }}>
                    {detail.genres.map(g => (
                      <span key={g} style={{
                        fontSize: 11, fontWeight: 500,
                        background: 'rgba(168,85,247,0.1)',
                        color: '#C084FC',
                        border: '1px solid rgba(168,85,247,0.2)',
                        padding: '3px 10px', borderRadius: 999,
                      }}>{g}</span>
                    ))}
                  </div>
                </div>
              )}
            </div>

            <div style={{ padding: '16px 24px 24px', borderTop: '1px solid rgba(42,45,62,0.5)' }}>
              {!user ? (
                <div style={{ display: 'flex', flexDirection: 'column', gap: 10 }}>
                  <p style={{ fontSize: 13, color: '#9CA3AF', textAlign: 'center', lineHeight: 1.5 }}>
                    Login with Discord to download manifests. Your daily download limit is based on your Discord role.
                  </p>
                  <button
                    type="button"
                    onClick={startDiscordLogin}
                    style={{
                      width: '100%',
                      background: '#5865F2',
                      color: '#fff',
                      border: 'none', borderRadius: 10,
                      padding: '14px',
                      fontSize: 14, fontWeight: 600,
                      display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 8,
                      boxShadow: '0 4px 20px rgba(88,101,242,0.35)',
                      transition: 'background 0.15s',
                    }}
                    onMouseEnter={e => (e.currentTarget.style.background = '#4752C4')}
                    onMouseLeave={e => (e.currentTarget.style.background = '#5865F2')}
                  >
                    <svg width="18" height="18" viewBox="0 0 127.14 96.36" xmlns="http://www.w3.org/2000/svg">
                      <path fill="#ffffff" d="M107.7,8.07A105.15,105.15,0,0,0,81.47,0a72.06,72.06,0,0,0-3.36,6.83A97.68,97.68,0,0,0,49,6.83,72.37,72.37,0,0,0,45.64,0,105.89,105.89,0,0,0,19.39,8.09C2.79,32.65-1.71,56.6.54,80.21h0A105.73,105.73,0,0,0,32.71,96.36,77.7,77.7,0,0,0,39.6,85.25a68.42,68.42,0,0,1-10.85-5.18c.91-.66,1.8-1.34,2.66-2a75.57,75.57,0,0,0,64.32,0c.87.71,1.76,1.39,2.66,2a68.68,68.68,0,0,1-10.87,5.19,77,77,0,0,0,6.89,11.1A105.25,105.25,0,0,0,126.6,80.22h0C129.24,52.84,122.09,29.11,107.7,8.07ZM42.45,65.69C36.18,65.69,31,60,31,53s5-12.74,11.43-12.74S54,46,53.89,53,48.84,65.69,42.45,65.69Zm42.24,0C78.41,65.69,73.25,60,73.25,53s5-12.74,11.44-12.74S96.23,46,96.12,53,91.08,65.69,84.69,65.69Z"/>
                    </svg>
                    Login with Discord
                  </button>
                </div>
              ) : (
                <>
                  <button
                    disabled={!canDownloadNow}
                    onClick={handleDownload}
                    style={{
                      width: '100%',
                      background: canDownloadNow ? '#A855F7' : 'rgba(168,85,247,0.3)',
                      color: '#fff',
                      border: 'none', borderRadius: 10,
                      padding: '14px',
                      fontSize: 14, fontWeight: 600,
                      cursor: canDownloadNow ? 'pointer' : 'not-allowed',
                      display: 'flex', alignItems: 'center', justifyContent: 'center', gap: 8,
                      transition: 'background 0.15s',
                      boxShadow: canDownloadNow ? '0 4px 20px rgba(168,85,247,0.3)' : 'none',
                    }}
                    onMouseEnter={e => { if (canDownloadNow) e.currentTarget.style.background = '#9333EA'; }}
                    onMouseLeave={e => { if (canDownloadNow) e.currentTarget.style.background = '#A855F7'; }}
                  >
                    {dlLoading ? (
                      <>
                        <span style={{
                          width: 14, height: 14, border: '2px solid rgba(255,255,255,0.3)',
                          borderTopColor: '#fff', borderRadius: '50%',
                          animation: 'spin 0.6s linear infinite', display: 'inline-block',
                        }} />
                        <style>{`@keyframes spin { to { transform: rotate(360deg); } }`}</style>
                        Downloading…
                      </>
                    ) : outOfQuota ? (
                      'Daily limit reached'
                    ) : (
                      <>
                        <svg width="15" height="15" fill="none" stroke="currentColor" strokeWidth="2.2" viewBox="0 0 24 24">
                          <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4"/>
                          <polyline points="7 10 12 15 17 10"/>
                          <line x1="12" y1="15" x2="12" y2="3"/>
                        </svg>
                        Download manifest via {SOURCE_INFO[source].name}
                      </>
                    )}
                  </button>

                  <div style={{
                    marginTop: 10, display: 'flex', alignItems: 'center', justifyContent: 'space-between',
                    gap: 10, fontSize: 12, color: '#9CA3AF',
                  }}>
                    <span>Logged in as {user.global_name || user.username}</span>
                    <span style={{ color: outOfQuota ? '#EF4444' : '#22C55E', fontWeight: 600 }}>
                      {user.downloads_remaining}/{user.daily_limit} downloads left today
                    </span>
                  </div>

                  {dlStatus && (
                    <p style={{
                      marginTop: 10, fontSize: 12, textAlign: 'center',
                      color: dlStatus.startsWith('✓') ? '#22C55E' : dlStatus.startsWith('✗') ? '#EF4444' : '#9CA3AF',
                    }}>
                      {dlStatus}
                    </p>
                  )}
                </>
              )}
            </div>
          </div>
        )}

        {!detail && !loading && (
          <div style={{
            textAlign: 'center', padding: '64px 24px',
            color: '#9CA3AF',
          }}>
            <svg width="48" height="48" fill="none" stroke="currentColor" strokeWidth="1.5" viewBox="0 0 24 24" style={{ margin: '0 auto 16px', opacity: 0.4 }}>
              <circle cx="11" cy="11" r="8"/><path d="m21 21-4.35-4.35"/>
            </svg>
            <p style={{ fontSize: 14 }}>Search for a Steam game to get started</p>
          </div>
        )}
      </div>
    </div>
  );
}

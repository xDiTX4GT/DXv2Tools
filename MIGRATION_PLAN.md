# MIGRATION_PLAN.md — Migrasi Backend DXv2Tools dari Python FastAPI ke Rust

> **Status:** dokumen analisis dan rencana. Tidak ada source code FastAPI yang diubah/dihapus, dan belum ada implementasi Rust yang dibuat.
>
> **Tanggal analisis:** 2026-12-08
>
> **Sumber yang dibaca:** seluruh file di `OldFastAPIBackend/` (lihat §19) dan kondisi awal project Rust (`Cargo.toml`, `src/lib.rs`, `api/index.rs`, `examples/dev-server.rs`, `vercel.json`, `Readme.MD`).
>
> **Prinsip:** perilaku didokumentasikan dari implementasi aktual, bukan dari nama fungsi. Bagian yang tidak dapat dipastikan dari repository ditandai **UNRESOLVED**.

---

## 1. Ringkasan eksekutif

Backend lama adalah aplikasi FastAPI kecil tetapi stateful:

- **20 endpoint aplikasi** (1 root, 10 admin, 4 auth, 5 API publik/download), ditambah endpoint dokumentasi otomatis FastAPI (`/docs`, `/redoc`, `/openapi.json`).
- **3 router**: `admin_router`, `auth_router`, `api_router`.
- **5 service**: `auth_service`, `authorization_service`, `depot_service`, `manifest_service`, `setting_service`.
- **Tidak ada repository layer.** Query SQLAlchemy ditulis langsung di router, dependency, dan service.
- **5 tabel**: `app_settings`, `users`, `user_sessions`, `download_records`, `oauth_states`.
- **Database:** PostgreSQL via SQLAlchemy + `psycopg2`, `NullPool` (koneksi baru tiap request/session).
- **Authentication:** dua jalur berbeda:
  - Admin: login username/password → mengembalikan API key; endpoint admin memakai header `X-API-Key`.
  - User: Discord OAuth2 → opaque bearer token yang disimpan di tabel `user_sessions`.
- **Authorization:** guild membership (opsional) + daily download quota berbasis role Discord yang tersimpan saat login.
- **Streaming:** manifest dan depot diteruskan sebagai `StreamingResponse`; upstream response body di-stream mentah, beberapa header diteruskan.
- **Rate limiting:** SlowAPI, in-memory, keyed by remote address. Hanya `/api/admin/login` dan `/api/depot/{depot_id}/{manifest_id}` yang dibatasi (5/menit).
- **External API:** Discord OAuth, Hubcap, Ryuu, ManifestHub2.
- **Tanpa Alembic/migration tool.** Tabel dibuat saat import (`create_all`) dan dua kolom legacy ditambahkan manual (`ensure_user_columns`).

Rekomendasi stack target: **Axum 0.8 + Tokio + SQLx (PostgreSQL) + reqwest + tower-http + tower-governor + chrono + serde**. Detail ada di §13–§14.

Risiko terbesar migrasi:

1. **Streaming + pencatatan download setelah stream selesai** sangat bergantung pada semantik `BackgroundTask`/generator Python. Di Vercel, pekerjaan setelah response tidak boleh diandalkan.
2. **Tidak ada migration tool** dan ada default timestamp/boolean yang dibuat di sisi Python, bukan di database. Query Rust harus mengisi kolom timestamp secara eksplisit atau schema harus dimigrasikan dengan hati-hati.
3. **Kompatibilitas kontrak HTTP**: FastAPI menghasilkan `422` untuk validasi, `{"detail": ...}` untuk error, redirect trailing slash 307, dan auto-docs. Axum defaultnya berbeda.
4. **Rate limiting in-memory** tidak konsisten di serverless multi-instance; perilaku IP di balik proxy juga perlu diputuskan.
5. **Raw streaming**: `httpx.aiter_raw()` mengirim byte terkompresi apa adanya. `reqwest` dapat otomatis men-decompress jika fitur compression aktif; ini harus dicegah agar `Content-Encoding`/`Content-Length` tetap valid.
6. **Secret sudah ada di file `.env` yang ikut terbaca di repository.** Nilai tidak disalin ke dokumen ini, tetapi migrasi harus memutar ulang secret dan memindahkannya ke secret manager.

---

## 2. Struktur backend saat ini

```
OldFastAPIBackend/
├── main.py                       # bootstrap FastAPI, CORS, rate-limit handler, create_all, ensure columns
├── requirements.txt              # fastapi, uvicorn, python-dotenv, slowapi, sqlalchemy, psycopg2-binary, httpx
├── .env                          # konfigurasi lokal/production (berisi secret; nilai tidak disalin)
└── app/
    ├── config.py                 # pembacaan env + konstanta URL upstream
    ├── database.py               # SQLAlchemy engine (NullPool), SessionLocal, Base
    ├── dependencies.py           # get_db, bearer/admin auth, settings helper, health, Hubcap proxies
    ├── limiter.py                # SlowAPI Limiter(key_func=get_remote_address)
    ├── models.py                 # 5 model SQLAlchemy
    ├── schemas.py                # 6 Pydantic model
    ├── routers/
    │   ├── admin_router.py       # 10 endpoint admin + query bisnis
    │   ├── api_router.py         # 5 endpoint health/status/manifest/depot/library
    │   └── auth_router.py        # 4 endpoint Discord OAuth/session
    └── services/
        ├── auth_service.py       # OAuth Discord, user upsert, session, quota, avatar
        ├── authorization_service.py # getter API key/cookie dari app_settings
        ├── depot_service.py      # stream ManifestHub2 depot
        ├── manifest_service.py   # stream manifest dari 3 source
        └── setting_service.py    # parsing setting Discord/role/quota
```

### 2.1 Tanggung jawab modul

| Modul | Tanggung jawab aktual |
|---|---|
| `main.py` | Membuat seluruh tabel via `models.Base.metadata.create_all`, menambah kolom `roles`/`in_guild` jika belum ada, membuat app, memasang exception handler rate limit, CORS, dan 3 router. |
| `config.py` | Memuat `.env`, membaca env, mendefinisikan konstanta URL upstream dan limit. |
| `database.py` | `create_engine(DATABASE_URL, poolclass=NullPool)`, `SessionLocal(autocommit=False, autoflush=False)`, `Base`. |
| `dependencies.py` | Dependency injection DB/auth; helper settings; health check; dua proxy HTTP Hubcap (status game, library stats). |
| `models.py` | Definisi tabel/relationship. |
| `schemas.py` | Validasi request dan response Pydantic. |
| `routers/admin_router.py` | Login admin, dashboard, daftar user, reset kuota, settings source/Discord, proxy usage Hubcap/Ryuu. Sebagian besar logika dan query ada di router ini. |
| `routers/api_router.py` | Health, status game, download manifest, download depot, library stats. |
| `routers/auth_router.py` | Redirect OAuth Discord, callback, profil user, logout. |
| `services/auth_service.py` | Membangun URL OAuth, state, exchange code, fetch member, upsert user, session token, quota, avatar, response user. |
| `services/authorization_service.py` | Membaca `hubcap_api_key`, `hubcap_cookie`, `ryuu2_cookie` dari `app_settings`. |
| `services/setting_service.py` | Membaca/menormalisasi setting Discord, role limits, dan menghitung daily limit user. |
| `services/manifest_service.py` | Membuka stream manifest dari Hubcap/Ryuu/ManifestHub2. |
| `services/depot_service.py` | Membuka stream depot ManifestHub2. |

### 2.2 Lifecycle startup

1. `app.config` memuat `OldFastAPIBackend/.env` (path dihitung dari lokasi file).
2. `app.database` membuat engine SQLAlchemy.
3. `main.py` meng-import `app.models`, lalu menjalankan `Base.metadata.create_all(bind=engine)` **saat import**.
4. `ensure_user_columns()` memeriksa tabel `users`; jika kolom `roles` belum ada, menambah `TEXT`; jika `in_guild` belum ada, menambah `BOOLEAN NOT NULL DEFAULT FALSE` (PostgreSQL) atau `DEFAULT 0` (dialek lain).
5. FastAPI dibuat, limiter dipasang, handler `RateLimitExceeded` didaftarkan, CORS middleware dipasang.
6. Router admin, auth, dan API didaftarkan.
7. Root endpoint `/` didaftarkan.

**Implikasi:** proses cold start melakukan DDL. Tidak ada mekanisme rollback/migration versioning. Jika database production sudah ada, `create_all` hanya membuat tabel yang belum ada; ia tidak mengubah tabel lama.

---

## 3. Arsitektur dan alur request

```
Client
  │
  ▼
CORSMiddleware (origin, credentials, methods=*, headers=*)
  │
  ▼
SlowAPI limiter (hanya endpoint berdekorasi)
  │
  ▼
FastAPI router
  │
  ├─ Dependency: get_db() → SessionLocal (NullPool) → close
  ├─ Dependency: get_bearer_token() → get_current_user() → user_sessions + users
  ├─ Dependency: verify_admin_key() → header X-API-Key
  └─ Parameter validation Pydantic/path/query/header
  │
  ▼
Router / Service
  ├─ SQLAlchemy query langsung ke PostgreSQL
  └─ httpx.AsyncClient → Discord / Hubcap / Ryuu / ManifestHub2
  │
  ▼
JSONResponse / RedirectResponse / StreamingResponse
```

Catatan arsitektur:

- Tidak ada layer repository/unit-of-work formal.
- Beberapa business logic berada di router (dashboard, list user, reset kuota, settings Discord, usage proxy).
- `dependencies.py` bukan hanya dependency; ia juga berisi helper settings, health check, dan pemanggilan HTTP upstream.
- `authorization_service.py` dan `setting_service.py` saling terkait: `setting_service` mengimpor `get_setting` dari `dependencies`, sedangkan `dependencies` mengimpor getter dari `authorization_service` secara lokal di dalam fungsi untuk menghindari circular import.
- Endpoint async tetap memakai SQLAlchemy sinkron; FastAPI menjalankannya di threadpool untuk dependency/handler sinkron, sedangkan handler async yang memakai session sinkron menjalankan query blocking di event loop (kecuali health check yang dibungkus `asyncio.to_thread`).

---

## 4. Daftar seluruh endpoint

Base path dari router:

- `admin_router`: prefix `/api/admin`, tag `Admin`
- `auth_router`: prefix `/api/auth`, tag `Auth`
- `api_router`: prefix `/api`, tag `API`

### 4.1 Tabel endpoint

| # | Method | Path | Auth | Rate limit | Request utama | Response sukses | Error yang didefinisikan |
|---|---|---|---|---|---|---|---|
| 1 | GET | `/` | Publik | – | – | `{"info":"OK"}` | – |
| 2 | POST | `/api/admin/login` | Publik | 5/menit/IP | JSON `AdminLoginRequest` | `AdminLoginResponse` | 401, 422, 429 |
| 3 | GET | `/api/admin/dashboard` | `X-API-Key` | – | – | objek dashboard | 422 (header hilang), 401 |
| 4 | GET | `/api/admin/users` | `X-API-Key` | – | – | array user admin | 422, 401 |
| 5 | POST | `/api/admin/users/{user_id}/reset-downloads` | `X-API-Key` | – | path int | `{reset, user}` | 404, 422, 401 |
| 6 | GET | `/api/admin/settings/source` | `X-API-Key` | – | – | 3 field source | 422, 401 |
| 7 | PUT | `/api/admin/settings/source` | `X-API-Key` | – | JSON `SourceSettingsUpdate` | 3 field source | 422, 401 |
| 8 | GET | `/api/admin/settings/discord` | `X-API-Key` | – | – | setting Discord | 422, 401 |
| 9 | PUT | `/api/admin/settings/discord` | `X-API-Key` | – | JSON `DiscordSettingsUpdate` | setting Discord | 422, 401 |
| 10 | GET | `/api/admin/hubcap/usage` | `X-API-Key` | – | – | JSON upstream Hubcap | 400, 502, status upstream, 422, 401 |
| 11 | GET | `/api/admin/ryuu/usage` | `X-API-Key` | – | – | `{count,limit,remaining,reset_in_seconds}` | 502, 422, 401 |
| 12 | GET | `/api/auth/discord/login` | Publik | – | – | 302 ke Discord | 503 |
| 13 | GET | `/api/auth/discord/callback` | Publik | – | query `code,state,error` | 302 ke frontend | Redirect dengan `error=...` |
| 14 | GET | `/api/auth/me` | Bearer | – | – | `DiscordUserResponse` | 401 |
| 15 | POST | `/api/auth/logout` | Bearer | – | – | `{"detail":"Logged out."}` | 401 |
| 16 | GET | `/api/health` | Publik | – | – | health object | 503 |
| 17 | GET | `/api/status/{app_id}` | Publik | – | path int | JSON upstream Hubcap | 404, status upstream, 500 |
| 18 | GET | `/api/manifest/{app_id}` | Bearer | – | path int, query `source` | stream file | 401, 403, 404, 429, 502, status upstream |
| 19 | GET | `/api/depot/{depot_id}/{manifest_id}` | Header API key depot | 5/menit/IP | path int, header `manifesthub2_depot_apikey` | stream file | 404, 502, status upstream, 422, 429 |
| 20 | GET | `/api/library-stats` | Publik | – | – | JSON upstream Hubcap | 404, status upstream, 500 |

> **Penting:** `422` pada endpoint admin berasal dari `Header(...)` yang wajib. Jika `X-API-Key` tidak dikirim, FastAPI tidak memanggil `verify_admin_key`, melainkan mengembalikan error validasi 422. Ini bukan 401. Endpoint depot juga 422 jika header `manifesthub2_depot_apikey` tidak ada.

FastAPI juga menyediakan endpoint dokumentasi otomatis (tidak didefinisikan di source):

| Method | Path | Keterangan |
|---|---|---|
| GET | `/docs` | Swagger UI |
| GET | `/redoc` | ReDoc |
| GET | `/openapi.json` | OpenAPI schema |

Apakah frontend/consumer memakai endpoint dokumentasi ini masih **UNRESOLVED**.

### 4.2 Kontrak detail per kelompok

#### 4.2.1 Root dan health

**GET `/`**

```json
{ "info": "OK" }
```

**GET `/api/health`**

Sukses (200):

```json
{
  "status": "ok",
  "checks": {
    "backend": "ok",
    "database": "ok"
  },
  "timestamp": "2026-12-08T00:00:00.000000+00:00"
}
```

Database tidak reachable (503): bentuk sama, `status` dan `checks.database` bernilai `"error"`.

`database_is_reachable()` menjalankan `SELECT 1` dan mencatat exception ke logger. `timestamp` adalah `datetime.now(timezone.utc).isoformat()`.

#### 4.2.2 Admin

**POST `/api/admin/login`**

Request:

```json
{ "username": "admin", "password": "..." }
```

Validasi Pydantic: `username` dan `password` minimal 1 karakter.

Sukses (200):

```json
{ "api_key": "<ADMIN_API_KEY>", "username": "admin" }
```

Error:

- `401 {"detail":"Incorrect username or password."}`
- `422` untuk body tidak valid.
- `429 {"detail":"Too many requests, please try again later. (5 per 1 minute)"}` — format detail berasal dari SlowAPI, teks tepatnya dapat bervariasi.

Catatan: `AdminLoginResponse.api_key` bertipe `str`. Jika `ADMIN_API_KEY` tidak diset, response validation FastAPI gagal → **500**, meskipun kredensial benar.

**GET `/api/admin/dashboard`**

Header: `X-API-Key: <ADMIN_API_KEY>`.

Sukses:

```json
{
  "total_users": 0,
  "downloads_today": 0,
  "unique_games_today": 0,
  "total_downloads": 0,
  "health": {
    "status": "ok",
    "backend": "ok",
    "database": "ok"
  },
  "generated_at": "2026-12-08T00:00:00.000000+00:00"
}
```

Arti query:

- `total_users`: `COUNT(*) FROM users`
- `downloads_today`: `COUNT(*) FROM download_records WHERE created_at >= awal hari UTC`
- `unique_games_today`: `COUNT(DISTINCT app_id)` dari filter yang sama
- `total_downloads`: `COUNT(*) FROM download_records`
- `health.database`: hasil `SELECT 1`

**GET `/api/admin/users`**

Mengembalikan array tanpa pagination, diurutkan `last_login_at DESC`. Setiap item:

```json
{
  "id": 1,
  "discord_id": "123456789012345678",
  "username": "user",
  "global_name": "User",
  "avatar_url": "https://cdn.discordapp.com/...",
  "roles": ["123"],
  "role_names": ["Role Name atau role id"],
  "in_guild": true,
  "downloads_today": 0,
  "daily_limit": 3,
  "downloads_remaining": 3,
  "last_login_at": "2026-12-08T00:00:00+00:00"
}
```

- `roles`: hasil parse JSON `users.roles`, deduplikasi sambil mempertahankan urutan.
- `role_names`: nama role dari setting jika ada, jika tidak memakai `role_id`.
- `in_guild`: `bool(user.in_guild)`.
- `daily_limit`: `max` dari limit role yang cocok; jika tidak ada role cocok, memakai default.
- `downloads_remaining`: `max(0, daily_limit - downloads_today)`.
- `last_login_at`: ISO string atau `null` (secara model tidak nullable, tetapi kode menangani null).

**POST `/api/admin/users/{user_id}/reset-downloads`**

- Cari user; jika tidak ada → `404 {"detail":"User not found."}`
- Hapus **hanya** `download_records` user tersebut dengan `created_at >= awal hari UTC`.
- Commit, lalu return:

```json
{
  "reset": 2,
  "user": { "...": "objek user yang sama seperti list users, downloads_today=0" }
}
```

**GET/PUT `/api/admin/settings/source`**

GET:

```json
{
  "hubcap_api_key": "",
  "hubcap_cookie": "",
  "ryuu_cookie": ""
}
```

PUT request:

```json
{
  "hubcap_api_key": "opsional",
  "hubcap_cookie": "opsional",
  "ryuu_cookie": "opsional"
}
```

Semua field opsional. Hanya field yang **bukan null** yang diproses; nilai di-`strip()`, lalu disimpan dengan key:

- `hubcap_api_key` → `app_settings.key = "hubcap_api_key"`
- `hubcap_cookie` → `app_settings.key = "hubcap_cookie"`
- `ryuu_cookie` → `app_settings.key = "ryuu2_cookie"`

Response sama seperti GET. Mengirim `null` tidak mengubah nilai; mengirim string kosong menghapus nilai menjadi `""`.

**GET/PUT `/api/admin/settings/discord`**

GET:

```json
{
  "guild_id": "",
  "default_daily_limit": 3,
  "role_limits": [
    { "role_id": "123", "role_name": "VIP", "daily_limit": 10 }
  ]
}
```

PUT request:

```json
{
  "guild_id": "opsional",
  "default_daily_limit": 3,
  "role_limits": [
    { "role_id": "123", "role_name": "VIP", "daily_limit": 10 }
  ]
}
```

- `default_daily_limit` **wajib** dan `>= 0`.
- `guild_id` opsional, di-`strip()`; `null`/kosong disimpan sebagai string kosong.
- `role_limits` default array kosong.
- `role_id` minimal 1 karakter; di-`strip()` dan dideduplikasi (yang kosong/duplikat dilewati).
- `role_name` opsional, di-`strip()`; `None` menjadi `""`.
- `daily_limit` `>= 0`.
- Setting yang ditulis: `discord_guild_id`, `discord_default_daily_limit`, `discord_role_limits` (JSON string).
- Response berupa hasil normalisasi dari service.

**GET `/api/admin/hubcap/usage`**

- Jika `hubcap_api_key` tidak ada → `400 {"detail":"Hubcap API key is not configured."}`
- Memanggil `GET https://hubcapmanifest.com/api/v1/user/stats` dengan `Authorization: Bearer <key>`, timeout 30 detik.
- Sukses: mengembalikan JSON upstream apa adanya.
- Upstream 401/403 → `502 {"detail":"The Hubcap API key is invalid or has expired. Update the API key in the Settings page."}`
- Upstream status lain → status yang sama; `detail` berupa JSON body upstream jika ada content, jika tidak berupa text. Jika body non-JSON tetapi content ada, pemanggilan `.json()` dapat melempar exception yang tidak ditangani → 500.
- `httpx.RequestError` → `502 {"detail":"Failed to connect to upstream API: <pesan>"}`.

**GET `/api/admin/ryuu/usage`**

- Memanggil `https://generator.ryuu.lol/api/download_count/1191376767169085453` (ID hardcoded), timeout 30 detik.
- Sukses:

```json
{
  "count": 0,
  "limit": 50,
  "remaining": 50,
  "reset_in_seconds": 0
}
```

- `count` dan `reset_in_seconds` diambil dari JSON upstream dengan `int(... or 0)`.
- `limit` **selalu 50** (`RYUU2_USAGE_LIMIT`).
- `remaining = max(50 - count, 0)`.
- Error HTTP/request/JSON parsing di dalam blok `try` → `502 {"detail":"Failed to fetch Ryuu2 usage."}`.
- Konversi `int(...)` dilakukan **di luar** blok `try`; jika upstream mengembalikan nilai non-numerik, exception tidak tertangkap → 500.

#### 4.2.3 Auth Discord

**GET `/api/auth/discord/login`**

- Jika `DISCORD_CLIENT_ID`, `DISCORD_CLIENT_SECRET`, atau `DISCORD_REDIRECT_URI` kosong → `503 {"detail":"Discord OAuth2 is not configured on the server."}`
- Membuat state acak `secrets.token_urlsafe(32)` dan menyimpannya di `oauth_states` dengan expiry 10 menit.
- Redirect `302` ke:

```
https://discord.com/oauth2/authorize
  ?client_id=...
  &redirect_uri=...
  &response_type=code
  &scope=identify+guilds.members.read
  &state=...
```

`scope` di-encode dengan `urlencode`, sehingga spasi menjadi `+`.

**GET `/api/auth/discord/callback`**

Query:

- `code` opsional
- `state` opsional
- `error` opsional

Alur:

1. Jika `error` ada → redirect ke frontend dengan `error=<nilai dari Discord>`.
2. Jika `code` atau `state` tidak ada → redirect `error=missing_code`.
3. `consume_oauth_state` mencari state, **menghapus record**, commit, lalu memeriksa `expires_at >= now`. State tidak valid/kedaluwarsa → redirect `error=invalid_state`.
4. `exchange_code_for_user`:
   - POST `https://discord.com/api/oauth2/token` form-urlencoded (`client_id`, `client_secret`, `grant_type=authorization_code`, `code`, `redirect_uri`), timeout 30.
   - Harus status 200 dan ada `access_token`.
   - GET `https://discord.com/api/users/@me` dengan bearer token.
5. Jika setting `discord_guild_id` ada, panggil `GET https://discord.com/api/users/@me/guilds/{guild_id}/member`.
   - 404 → user dianggap tidak ada di guild; `role_ids=[]`, `in_guild=False`.
   - Status non-200/non-404 → exception → `oauth_failed`.
6. `upsert_user` menyimpan profil, roles, in_guild, `last_login_at`.
7. Membuat session token `secrets.token_urlsafe(48)` dengan expiry `SESSION_TTL_DAYS`.
8. Redirect ke frontend:
   - Sukses: `{FRONTEND_URL}/#auth_callback=1&token=<token>`
   - Error: `{FRONTEND_URL}/#auth_callback=1&error=<error>`

Semua redirect memakai `302`. `urlencode` memakai `quote_plus`; token URL-safe umumnya tidak berubah.

**GET `/api/auth/me`**

Bearer token wajib. Sukses 200:

```json
{
  "discord_id": "123",
  "username": "user",
  "global_name": "User",
  "avatar_url": "https://cdn.discordapp.com/...",
  "downloads_today": 0,
  "daily_limit": 3,
  "downloads_remaining": 3
}
```

Field mengikuti `DiscordUserResponse`; field ekstra dari implementasi akan difilter oleh `response_model`.

**POST `/api/auth/logout`**

- Hanya membutuhkan format header bearer yang valid; token yang tidak ada di DB tetap menghasilkan 200.
- Menghapus session jika ada.
- Response: `{"detail":"Logged out."}`.

#### 4.2.4 Status, manifest, depot, library

**GET `/api/status/{app_id}`**

- Memakai key `hubcap_api_key` dari `app_settings`.
- GET `https://hubcapmanifest.com/api/v1/status/{app_id}` dengan `Authorization: Bearer <key>`, timeout 30.
- Jika key tidak ada, header menjadi `Authorization: Bearer None` (bukan error lokal).
- 200 → JSON upstream apa adanya.
- 404 → `404 {"detail":"Game not found."}`
- Status lain → status upstream dengan `detail` `"Failed to fetch manifest status."`.
- `httpx.RequestError` **tidak ditangkap** → 500.

**GET `/api/manifest/{app_id}`**

Query:

- `source`: `"hubcap" | "ryuu" | "ManifestHub2"`, default `"ManifestHub2"`; case-sensitive.

Auth/otorisasi:

1. Bearer user wajib; token tidak valid/expired → 401.
2. Jika `discord_guild_id` diset dan `user.in_guild == false` → 403 dengan pesan agar join Discord dan login ulang.
3. Hitung `daily_limit` user. Jika `downloads_today >= daily_limit` → 429 dengan detail `Daily download limit reached (<limit>/day). Please try again tomorrow.`
4. Pilih source:
   - `ManifestHub2` → `GET https://codeload.github.com/SSMGAlt/ManifestHub2/zip/refs/heads/{app_id}` dengan `Accept: application/zip, application/octet-stream, */*`.
   - `ryuu` → butuh setting `ryuu2_cookie`; jika tidak ada → `ValueError` → endpoint 401 dengan pesan **"Hubcap API key is not configured."** (pesan lama, tidak akurat). Request ke `https://generator.ryuu.lol/download?appid={app_id}&file_type=manifest` dengan `Cookie` dan `Referer: https://generator.ryuu.lol`.
   - `hubcap` → butuh `hubcap_api_key`; jika tidak ada → 401. Request ke `https://hubcapmanifest.com/api/v1/manifest/{app_id}` dengan bearer dan Accept yang sama.
5. Upstream dibuka dengan `httpx.AsyncClient(timeout=60, follow_redirects=True)`, `send(..., stream=True)`.
6. Error sebelum stream:
   - `httpx.RequestError` → `502 {"detail":"Failed to reach <source> manifest source."}`
   - 404 → `404 {"detail":"Manifest not found on <source>."}`
   - Hubcap 401/403 → status yang sama, `{"detail":"Invalid Hubcap API key."}`
   - Status non-200 lain → status yang sama, `{"detail":"Failed to download manifest from <source>."}`
7. Response sukses adalah `StreamingResponse` dengan status upstream (200), body `response.aiter_raw()`.
8. Header response:
   - `x-downloads-remaining`: `max(0, downloads_remaining_before - 1)`
   - `x-downloads-limit`: daily limit
   - Jika ada di upstream: `content-type`, `content-length`, `content-disposition`, `content-encoding`
9. Pencatatan download:
   - Dilakukan **setelah** iterasi body selesai tanpa exception.
   - Memakai session DB baru (`SessionLocal`) di thread terpisah.
   - Insert `download_records(user_id, app_id, source)`.
   - Jika pencatatan gagal, exception di-log; response sudah terlanjur dikirim.
10. Cleanup: `response.aclose()` dan `client.aclose()` di `finally`, plus `BackgroundTask(cleanup)` untuk menutup body iterator dan client.

**GET `/api/depot/{depot_id}/{manifest_id}`**

Header wajib: `manifesthub2_depot_apikey` (dikirim client; bukan setting server).

Rate limit: 5/menit/IP.

- URL upstream: `https://api.manifesthub2.filegear-sg.me/manifest?apikey={manifesthub2_depot_apikey}&depotid={depot_id}&manifestid={manifest_id}` (nilai header dimasukkan langsung tanpa URL encoding).
- `httpx.AsyncClient(timeout=60, follow_redirects=True)`, stream.
- Tidak memakai user auth, tidak mengecek kuota, tidak mencatat `download_records`.
- `ValueError` → 401 `"API key is not configured."` tetapi **tidak ada kode yang melempar `ValueError`** di `depot_service`, sehingga cabang ini praktis dead code.
- `httpx.RequestError` → `502 {"detail":"Failed to reach depot source."}`
- 404 → `404 {"detail":"Manifest not found on server."}`
- Status lain non-200 → status yang sama, `{"detail":"Failed to download manifest from server."}`
- Sukses: stream raw, forward `content-type`, `content-length`, `content-disposition`, `content-encoding`; `BackgroundTask(client.aclose)`.

**GET `/api/library-stats`**

- Membaca `hubcap_cookie` dari `app_settings`.
- GET `https://hubcapmanifest.com/api/library-stats` dengan:
  - `User-Agent: Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/158.0.0.0 Safari/537.36`
  - `Cookie: <hubcap_cookie>` (jika tidak ada menjadi `Cookie: None`)
- 200 → JSON upstream apa adanya.
- 404 → `404 {"detail":"Library not found."}`
- Status lain → status upstream dengan `detail` `"Failed to fetch library stats."`.
- `httpx.RequestError` tidak ditangkap → 500.

---

## 5. Request/response schema

### 5.1 Pydantic model (`app/schemas.py`)

| Model | Field | Tipe | Aturan | Dipakai |
|---|---|---|---|---|
| `AdminLoginRequest` | `username` | `str` | min length 1 | Body `POST /api/admin/login` |
| | `password` | `str` | min length 1 | Body `POST /api/admin/login` |
| `AdminLoginResponse` | `api_key` | `str` | wajib | Response login |
| | `username` | `str` | wajib | Response login |
| `DiscordUserResponse` | `discord_id` | `str` | wajib | Response `/api/auth/me` |
| | `username` | `str` | wajib | |
| | `global_name` | `str \| None` | default `None` | |
| | `avatar_url` | `str \| None` | default `None` | |
| | `downloads_today` | `int` | wajib | |
| | `daily_limit` | `int` | wajib | |
| | `downloads_remaining` | `int` | wajib | |
| `SourceSettingsUpdate` | `hubcap_api_key` | `str \| None` | default `None` | Body `PUT /api/admin/settings/source` |
| | `hubcap_cookie` | `str \| None` | default `None` | |
| | `ryuu_cookie` | `str \| None` | default `None` | |
| `DiscordRoleLimit` | `role_id` | `str` | min length 1 | Item `role_limits` |
| | `role_name` | `str \| None` | default `None` | |
| | `daily_limit` | `int` | `>= 0` | |
| `DiscordSettingsUpdate` | `guild_id` | `str \| None` | default `None` | Body `PUT /api/admin/settings/discord` |
| | `default_daily_limit` | `int` | wajib, `>= 0` | |
| | `role_limits` | `list[DiscordRoleLimit]` | default `[]` | |

Catatan Pydantic:

- Field tambahan pada request diabaikan (default Pydantic v2: `extra=ignore`); tidak menolak unknown fields.
- Error validasi FastAPI berbentuk `422` dengan `{"detail":[{"type":..., "loc":[...], "msg":..., "input":...}, ...]}`.
- `response_model` hanya dipakai pada login dan `/me`. Endpoint lain mengembalikan dict/JSON langsung, sehingga tidak difilter schema.

### 5.2 Schema inline (bukan Pydantic)

| Response | Bentuk |
|---|---|
| Dashboard admin | `total_users:int`, `downloads_today:int`, `unique_games_today:int`, `total_downloads:int`, `health:{status,backend,database}`, `generated_at:str` |
| User admin | `id:int`, `discord_id:str`, `username:str`, `global_name:str?`, `avatar_url:str?`, `roles:str[]`, `role_names:str[]`, `in_guild:bool`, `downloads_today:int`, `daily_limit:int`, `downloads_remaining:int`, `last_login_at:str?` |
| Source settings | `hubcap_api_key:str`, `hubcap_cookie:str`, `ryuu_cookie:str` |
| Discord settings | `guild_id:str`, `default_daily_limit:int`, `role_limits:[{role_id:str, role_name:str, daily_limit:int}]` |
| Ryuu usage | `count:int`, `limit:int`, `remaining:int`, `reset_in_seconds:int` |
| Health | `status:str`, `checks:{backend:str,database:str}`, `timestamp:str` |
| Error standar | `{"detail": <string atau struktur upstream>}` |
| Rate limit | `{"detail":"Too many requests, please try again later. (<limit>)"}` |

---

## 6. Database schema dan query

### 6.1 Schema tabel (disimpulkan dari `models.py`)

> **Status:** DDL di bawah adalah rekonstruksi dari model SQLAlchemy. Nama index/constraint aktual, tipe sequence, dan kemungkinan kolom legacy di database production **belum diverifikasi** (lihat `UNRESOLVED-01`).

```sql
CREATE TABLE app_settings (
    key         VARCHAR(100) NOT NULL,
    value       TEXT         NOT NULL,
    updated_at  TIMESTAMPTZ  NOT NULL,
    PRIMARY KEY (key)
);
-- Model memakai index=True pada primary key; kemungkinan ada index tambahan
-- ix_app_settings_key (redundan dengan PK).

CREATE TABLE users (
    id             SERIAL       NOT NULL,
    discord_id     VARCHAR(32)  NOT NULL,
    username       VARCHAR(100) NOT NULL,
    global_name    VARCHAR(100),
    email          VARCHAR(255),
    avatar         VARCHAR(255),
    roles          TEXT,
    in_guild       BOOLEAN      NOT NULL,
    created_at     TIMESTAMPTZ  NOT NULL,
    last_login_at  TIMESTAMPTZ  NOT NULL,
    PRIMARY KEY (id)
);
-- unique + index pada discord_id (nama index aktual perlu diverifikasi)
-- roles dan in_guild dapat berasal dari ensure_user_columns(), bukan create_all awal.

CREATE TABLE user_sessions (
    token       VARCHAR(128) NOT NULL,
    user_id     INTEGER      NOT NULL,
    created_at  TIMESTAMPTZ  NOT NULL,
    expires_at  TIMESTAMPTZ  NOT NULL,
    PRIMARY KEY (token),
    FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
);
-- index pada user_id dan token (token sudah PK).

CREATE TABLE download_records (
    id          SERIAL      NOT NULL,
    user_id     INTEGER     NOT NULL,
    app_id      INTEGER     NOT NULL,
    source      VARCHAR(32) NOT NULL,
    created_at  TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (id),
    FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
);
-- index pada user_id dan created_at.

CREATE TABLE oauth_states (
    state       VARCHAR(128) NOT NULL,
    created_at  TIMESTAMPTZ  NOT NULL,
    expires_at  TIMESTAMPTZ  NOT NULL,
    PRIMARY KEY (state)
);
-- index pada state (sudah PK).
```

Catatan penting tentang default:

- `updated_at`, `created_at`, `last_login_at`, `expires_at` memakai default **Python-side** (`default=lambda: datetime.now(timezone.utc)`), bukan `server_default`. DDL SQLAlchemy umumnya membuat kolom `NOT NULL` **tanpa default database**.
- `in_guild` di model memakai `default=False` Python-side. Jika kolom ditambahkan oleh `ensure_user_columns()`, barulah ada `DEFAULT FALSE`/`DEFAULT 0` di database.
- Karena itu, INSERT dari Rust **wajib** mengisi timestamp secara eksplisit. Jangan mengandalkan `DEFAULT now()` kecuali schema dimigrasikan untuk menambahkannya.
- `created_at` pada `user_sessions` dan `oauth_states` juga tidak punya default DB.
- `users.discord_id` unik; `upsert_user` mengandalkan query select lalu insert/update, bukan `ON CONFLICT`.
- Relationship ORM memakai `cascade="all, delete-orphan"`, tetapi di level database yang menjamin penghapusan anak adalah `ON DELETE CASCADE`.

### 6.2 Pengelolaan schema saat startup

`main.py`:

```python
models.Base.metadata.create_all(bind=engine)
ensure_user_columns()
```

- `create_all` hanya membuat tabel yang belum ada; tidak mengubah tabel yang sudah ada.
- `ensure_user_columns`:
  - hanya berjalan jika tabel `users` ada;
  - membaca daftar kolom via inspector;
  - menambahkan `roles TEXT` jika belum ada;
  - menambahkan `in_guild BOOLEAN NOT NULL DEFAULT FALSE` (PostgreSQL) atau `DEFAULT 0` jika belum ada;
  - menjalankan `ALTER TABLE` dalam transaksi.
- Tidak ada tabel versi migration, tidak ada rollback, tidak ada penanganan perubahan tipe/constraint.

**Rencana Rust:** jangan meniru `create_all` secara buta di production. Pilihan yang perlu dikonfirmasi:

1. **Baseline migration** idempotent (`CREATE TABLE IF NOT EXISTS`, `ALTER TABLE ... ADD COLUMN IF NOT EXISTS`) dijalankan sekali secara manual/CI, atau
2. Rust hanya melakukan **schema verification** dan tidak pernah DDL, atau
3. Migration tool (SQLx migrate) dengan baseline yang cocok dengan schema existing.

Untuk kompatibilitas dengan database lama, opsi 2 atau 3 lebih aman. Jika opsi 1 dipakai, harus dipastikan tidak mengubah data/constraint lama.

### 6.3 Inventaris query

| Lokasi/fungsi | Operasi SQL/ORM | Filter/urutan | Catatan |
|---|---|---|---|
| `dependencies.get_db` | Buka `SessionLocal`, yield, close | – | `NullPool`: koneksi tidak di-pool oleh SQLAlchemy. |
| `dependencies.get_setting` | `SELECT * FROM app_settings WHERE key = ? LIMIT 1` | `key` | Mengembalikan objek atau `None`. |
| `dependencies.set_setting` | `SELECT` lalu `INSERT` atau `UPDATE`; commit; refresh | `key` | `updated_at` di-set manual saat update. Ada race select-then-insert. |
| `dependencies.database_is_reachable` | `SELECT 1` | – | Exception di-log, return bool. |
| `admin_router.dashboard` | `COUNT(users)`, `COUNT(download_records)` hari ini, `COUNT(DISTINCT app_id)` hari ini, `COUNT(download_records)` total | `created_at >= awal hari UTC` | Empat query terpisah. |
| `admin_router.list_users` | `SELECT user_id, COUNT(id) FROM download_records WHERE created_at >= ? GROUP BY user_id`; `SELECT * FROM users ORDER BY last_login_at DESC` | hari ini | Tanpa pagination; map counts ke user. |
| `admin_router.reset_user_downloads` | `SELECT user WHERE id = ?`; `DELETE FROM download_records WHERE user_id = ? AND created_at >= ?`; commit | user + hari ini | `synchronize_session=False`. |
| `admin_router.get_source_settings` | Tiga `get_setting` | key source | – |
| `admin_router.update_source_settings` | Tiga `set_setting` | key source | Tiap set melakukan commit sendiri. |
| `admin_router.read_discord_settings` | Baca 3 setting + parse JSON | key Discord | – |
| `admin_router.update_discord_settings` | Tiga `set_setting` | key Discord | Commit per setting. |
| `auth_service.create_oauth_state` | `INSERT oauth_states`; commit | – | State acak 32 byte URL-safe. |
| `auth_service.consume_oauth_state` | `SELECT oauth_states WHERE state = ?`; `DELETE`; commit | state | Record dihapus sebelum cek expiry. |
| `auth_service.upsert_user` | `SELECT users WHERE discord_id = ?`; `INSERT`/`UPDATE`; commit; refresh | discord_id | Update profil, roles JSON, in_guild, last_login. |
| `auth_service.create_user_session` | `INSERT user_sessions`; commit | – | Token 48 byte URL-safe, expiry TTL hari. |
| `auth_service.get_user_by_token` | `SELECT user_sessions WHERE token = ?`; join/lazy user; delete jika expired; commit | token | Expiry dicek saat akses. |
| `auth_service.delete_session` | `SELECT` lalu `DELETE`; commit | token | Tidak error jika tidak ada. |
| `auth_service.downloads_today` | `COUNT(download_records)` | user + hari ini | – |
| `auth_service.record_download` | `INSERT download_records`; commit | – | Dipanggil dari session baru setelah stream. |
| `setting_service.get_discord_guild_id` | `get_setting("discord_guild_id")` | – | Trim, kosong → `None`. |
| `setting_service.get_default_daily_limit` | `get_setting("discord_default_daily_limit")` | – | Fallback env `DOWNLOAD_DAILY_LIMIT`; invalid → fallback. |
| `setting_service.get_discord_role_limits` | `get_setting("discord_role_limits")` + parse JSON | – | Item invalid dilewati; dedupe role_id. |
| `setting_service.get_user_role_ids` | Parse `users.roles` JSON | – | Dedupe, pertahankan urutan. |
| `main.ensure_user_columns` | `inspect` tabel/kolom; `ALTER TABLE users ADD COLUMN` | – | Idempotent berdasarkan daftar kolom. |

### 6.4 Konsistensi dan konkurensi

- **Kuota tidak atomik**: `quota_exceeded` membaca count, lalu request berjalan, lalu `record_download` menambah row. Dua request bersamaan dapat melampaui limit.
- **`set_setting` tidak atomik**: dua request dapat sama-sama melihat `None` dan mencoba insert; primary key akan menolak salah satu.
- **`upsert_user` tidak atomik**: dua callback login bersamaan dapat mencoba insert `discord_id` yang sama; unique index akan menolak salah satu.
- **Session cleanup lazy**: session expired dihapus saat token dipakai; tidak ada job cleanup.
- **OAuth state cleanup lazy**: hanya dihapus saat callback; state kedaluwarsa yang tidak pernah dipakai menumpuk.
- **`NullPool`**: setiap request membuka koneksi baru. Di serverless, perilaku ini menghindari koneksi idle, tetapi menambah latency dan beban ke pooler database.

---

## 7. Authentication dan authorization

### 7.1 Admin

**Login** (`POST /api/admin/login`):

`verify_admin_credentials`:

1. Jika `ADMIN_USERNAME` dan `ADMIN_PASSWORD` **keduanya tidak None**:
   - bandingkan username dan password dengan `secrets.compare_digest`.
   - `ADMIN_API_KEY` tidak dipakai untuk memverifikasi login.
2. Jika tidak, dan `ADMIN_API_KEY` tidak None:
   - username harus literal `"admin"`;
   - password dibandingkan constant-time dengan `ADMIN_API_KEY`.
3. Jika `ADMIN_API_KEY` None → login selalu gagal.

**Endpoint admin**:

- `verify_admin_key(x_api_key: str = Header(...))`
- Header yang diharapkan: `X-API-Key`.
- Jika `ADMIN_API_KEY` None atau nilainya tidak sama (constant-time) → `401 {"detail":"Invalid API Key"}`.
- Header hilang → `422` validasi FastAPI.
- Tidak ada expiry, rotasi, atau scope. Satu key membuka semua endpoint admin.
- Key dikembalikan mentah oleh login dan disimpan client (kemungkinan di frontend).

### 7.2 User (Discord OAuth2)

1. User membuka `/api/auth/discord/login`.
2. Server membuat `oauth_states.state` acak dan expiry 10 menit.
3. Redirect ke Discord dengan scope `identify guilds.members.read`.
4. Callback memvalidasi state satu kali pakai.
5. Server menukar `code` menjadi access token, mengambil profil `@me`, dan (jika guild dikonfigurasi) member guild.
6. User di-upsert ke `users`.
7. Server membuat opaque token di `user_sessions`.
8. Frontend menerima token di URL fragment.
9. Request user mengirim `Authorization: Bearer <token>`.

Sifat token:

- Bukan JWT; tidak ditandatangani; hanya string acak yang dicari di DB.
- Disimpan mentah di database (tidak di-hash).
- TTL `SESSION_TTL_DAYS` (default 7 hari), tidak sliding.
- Expired session dihapus saat token dipakai.
- Logout menghapus row session.

Informasi user yang disimpan saat login:

- `discord_id`, `username`, `global_name`, `email`, `avatar`, `roles`, `in_guild`, `last_login_at`.
- `roles` disimpan sebagai JSON array string yang di-`sorted(set(...))`.
- `in_guild` hanya diperbarui saat login. Jika user keluar/masuk guild, harus login ulang agar status berubah.
- Scope tidak meminta `email`, sehingga `email` biasanya `null` meskipun kolom tersedia.
- `avatar_url` dibuat dari CDN Discord:
  - jika `avatar` ada: `https://cdn.discordapp.com/avatars/{discord_id}/{avatar}.png?size=128`
  - jika tidak: index default `(int(discord_id) >> 22) % 6`, fallback 0 jika parsing gagal.

### 7.3 Authorization matrix

| Endpoint | Publik | User bearer | Admin `X-API-Key` | Catatan |
|---|---:|---:|---:|---|
| `GET /` | ✅ | – | – | |
| `POST /api/admin/login` | ✅ | – | – | Rate limited. |
| `GET /api/admin/*` lainnya | – | – | ✅ | Termasuk settings dan usage. |
| `GET /api/auth/discord/login` | ✅ | – | – | Bisa 503 jika OAuth belum dikonfigurasi. |
| `GET /api/auth/discord/callback` | ✅ | – | – | State satu kali pakai. |
| `GET /api/auth/me` | – | ✅ | – | |
| `POST /api/auth/logout` | – | ✅ | – | Token tidak harus masih ada. |
| `GET /api/health` | ✅ | – | – | |
| `GET /api/status/{app_id}` | ✅ | – | – | Memakai key Hubcap server. |
| `GET /api/manifest/{app_id}` | – | ✅ | – | + guild check + quota. |
| `GET /api/depot/...` | ✅ | – | – | Hanya header API key depot dari client + rate limit. |
| `GET /api/library-stats` | ✅ | – | – | Memakai cookie Hubcap server. |

### 7.4 Guild membership dan daily limit

- Guild gate hanya aktif jika setting `discord_guild_id` tidak kosong.
- Jika aktif dan `users.in_guild == false` → manifest 403.
- Daily limit:
  - default: setting `discord_default_daily_limit`, fallback env `DOWNLOAD_DAILY_LIMIT` (default 3).
  - role limit: setting `discord_role_limits`, array `{role_id, role_name, daily_limit}`.
  - user role IDs dari `users.roles`.
  - jika beberapa role cocok, **limit tertinggi** yang dipakai.
  - jika tidak ada role cocok, default.
- Kuota dihitung dari jumlah `download_records` user sejak tengah malam UTC.
- Depot download **tidak** terkena kuota/guild gate.
- Status, library stats, health tidak memerlukan user auth.

### 7.5 Observasi keamanan (bukan instruksi perubahan)

- File `.env` berisi kredensial dan ikut terbaca di repository. Nilai tidak disalin di sini, tetapi sebaiknya dianggap sudah bocor dan diputar ulang.
- Admin API key dan cookie/API key upstream disimpan plaintext di `app_settings`; endpoint admin mengembalikannya ke client.
- Bearer token session disimpan plaintext; jika database bocor, session aktif dapat dipakai.
- Tidak ada pembatasan CORS yang ketat jika `ALLOWED_ORIGINS` kosong: fallback `*`.
- Tidak ada security headers, CSRF token, atau pembatasan ukuran response.
- Rate limit hanya pada dua endpoint dan berbasis memori proses.

---

## 8. Middleware, dependency, dan error handling

### 8.1 Middleware

**CORS** (`main.py`):

- `allow_origins = ALLOWED_ORIGINS or ["*"]`
- `allow_credentials = bool(ALLOWED_ORIGINS)`
- `allow_methods = ["*"]`
- `allow_headers = ["*"]`
- Jika `ALLOWED_ORIGINS` kosong: origin `*`, credentials `false`.
- Jika diisi (mis. satu origin): credentials `true`.

**SlowAPI** (`app/limiter.py`):

- `Limiter(key_func=get_remote_address)`
- Penyimpanan default in-memory.
- Dekorator:
  - `POST /api/admin/login` → `5/minute`
  - `GET /api/depot/{depot_id}/{manifest_id}` → `5/minute`
- Handler `RateLimitExceeded` → status 429, body `{"detail":"Too many requests, please try again later. (<exc.detail>)"}`.
- Tidak mengaktifkan header rate-limit tambahan (`headers_enabled` default false).
- `get_remote_address` memakai `request.client.host`; di balik reverse proxy, ini bisa menjadi IP proxy, bukan IP client.

Tidak ada middleware logging, request ID, compression, timeout, atau security headers.

### 8.2 Dependency graph

```
get_db() ─────────────┬─> get_current_user() ──> route user
                     ├─> verify_admin_key() ──> route admin
                     ├─> get_hubcap_game_status()
                     ├─> get_hubcap_library_stats()
                     └─> route langsung (dashboard, manifest, dll.)

get_bearer_token() ──> get_current_user()
                     └─> logout

verify_admin_credentials() ──> login (tanpa dependency header)
```

- `get_current_user` mengimpor `get_user_by_token` secara lokal di dalam fungsi.
- `get_hubcap_game_status` dan `get_hubcap_library_stats` mengimpor getter authorization secara lokal.
- Tidak ada dependency untuk rate limit; dekorator SlowAPI yang menangani.

### 8.3 Error handling dan status code

| Sumber | Status | Body |
|---|---|---|
| HTTPException dengan detail string | Sesuai `status_code` | `{"detail": "<string>"}` |
| `HTTPException(404, "Game not found.")` | 404 | `{"detail":"Game not found."}` |
| Validasi Pydantic/path/query/header | 422 | `{"detail":[...]}` |
| `RateLimitExceeded` handler | 429 | `{"detail":"Too many requests, please try again later. (...)"}` |
| Header `X-API-Key` hilang | 422 | error validasi FastAPI |
| Header `manifesthub2_depot_apikey` hilang | 422 | error validasi FastAPI |
| `ADMIN_API_KEY` tidak diset saat login sukses | 500 | response validation error (bukan JSON `detail` standar) |
| Exception tak tertangkap (mis. `httpx.RequestError` di status/library) | 500 | default FastAPI/Starlette |
| Route tidak ada | 404 | `{"detail":"Not Found"}` |
| Method salah | 405 | `{"detail":"Method Not Allowed"}` |
| Trailing slash | 307 | redirect ke path tanpa slash (Starlette `redirect_slashes=True`) |

**Tidak ada global exception handler** selain rate limit. Error upstream yang sudah menjadi `httpx.HTTPStatusError` ditangani secara eksplisit hanya di beberapa endpoint.

---

## 9. External API integrations

### 9.1 Ringkasan

| Layanan | Fungsi | Method & URL | Auth/header | Timeout | Redirect | Penanganan error |
|---|---|---|---|---|---|---|
| Discord | Authorize | `GET https://discord.com/oauth2/authorize?...` | query params | – | browser | – |
| Discord | Tukar code | `POST https://discord.com/api/oauth2/token` | form `client_id`, `client_secret`, `grant_type`, `code`, `redirect_uri` | 30s | default httpx (tidak follow) | non-200 → `ValueError` → callback `oauth_failed` |
| Discord | Profil user | `GET https://discord.com/api/users/@me` | `Authorization: Bearer <access_token>` | 30s | tidak follow | non-200 → `ValueError` |
| Discord | Member guild | `GET https://discord.com/api/users/@me/guilds/{guild_id}/member` | bearer | 30s | tidak follow | 404 → `None`; status lain → `ValueError` |
| Hubcap | Status game | `GET https://hubcapmanifest.com/api/v1/status/{app_id}` | `Authorization: Bearer <hubcap_api_key>` | 30s | tidak follow | 200 JSON; 404 → 404; lainnya → status upstream; RequestError tidak ditangkap |
| Hubcap | Manifest | `GET https://hubcapmanifest.com/api/v1/manifest/{app_id}` | bearer + `Accept: application/zip, application/octet-stream, */*` | 60s | follow | 404/401/403/status lain dipetakan; stream |
| Hubcap | User stats | `GET https://hubcapmanifest.com/api/v1/user/stats` | bearer | 30s | tidak follow | 401/403 → 502; status lain → status upstream; RequestError → 502 |
| Hubcap | Library stats | `GET https://hubcapmanifest.com/api/library-stats` | `Cookie: <hubcap_cookie>`, UA Chrome | 30s | tidak follow | 404 → 404; status lain → status upstream; RequestError tidak ditangkap |
| Ryuu | Manifest | `GET https://generator.ryuu.lol/download?appid={app_id}&file_type=manifest` | `Cookie: <ryuu2_cookie>`, `Referer: https://generator.ryuu.lol` | 60s | follow | sama seperti manifest |
| Ryuu | Usage | `GET https://generator.ryuu.lol/api/download_count/1191376767169085453` | – | 30s | tidak follow | HTTP/request/JSON → 502; nilai non-numerik → 500 |
| ManifestHub2 | Manifest | `GET https://codeload.github.com/SSMGAlt/ManifestHub2/zip/refs/heads/{app_id}` | `Accept` | 60s | follow | sama seperti manifest |
| ManifestHub2 | Depot | `GET https://api.manifesthub2.filegear-sg.me/manifest?apikey={key}&depotid={depot_id}&manifestid={manifest_id}` | API key dari client di query | 60s | follow | 404/status lain dipetakan; stream |

### 9.2 Detail perilaku upstream yang harus dipertahankan/diputuskan

- **Redirect policy tidak seragam.** `manifest_service` dan `depot_service` memakai `follow_redirects=True`; OAuth, status, usage, dan library stats tidak. `reqwest` default mengikuti redirect (hingga 10). Ini harus dikonfigurasi per client/request agar tidak mengubah perilaku.
- **Tidak ada automatic decompression yang diandalkan.** `httpx.aiter_raw()` menghasilkan byte mentah. Header `content-encoding` dan `content-length` diteruskan. Di Rust, jangan mengaktifkan `gzip`/`brotli`/`deflate` pada `reqwest` untuk client streaming, atau gunakan `no_gzip`/`no_brotli`/`no_deflate`, agar body tidak didekompresi sementara header lama tetap diteruskan.
- **Header User-Agent** hanya diset eksplisit pada library stats. Request lain memakai default `httpx`/`reqwest`; jika upstream memblokir UA tertentu, perilaku dapat berubah.
- **API key/cookie tidak ada**:
  - Hubcap status: header menjadi `Bearer None`.
  - Hubcap library stats: header menjadi `Cookie: None`.
  - Manifest hubcap/ryuu: dicek dan menghasilkan 401.
- **URL encoding**: parameter depot `manifesthub2_depot_apikey` dimasukkan langsung ke string URL tanpa encoding. Jika key mengandung karakter khusus, URL dapat rusak. Rust perlu memutuskan apakah mempertahankan perilaku ini atau memperbaikinya.
- **Hardcoded ID**: URL usage Ryuu memuat Discord user ID `1191376767169085453`; bukan env dan bukan parameter.
- **Tidak ada retry/circuit breaker** pada semua integrasi.
- **TLS/root CA**: Rust `reqwest` dengan rustls perlu CA bundle yang tersedia di Vercel (webpki-roots atau native certs).

---

## 10. Streaming dan file download

### 10.1 Manifest (`GET /api/manifest/{app_id}`)

Urutan aktual:

1. Autentikasi bearer → user.
2. Guild gate (jika guild dikonfigurasi).
3. Quota check.
4. Buka koneksi upstream dengan `httpx.AsyncClient(timeout=60, follow_redirects=True)` dan `client.send(request, stream=True)`.
5. Petakan status error sebelum body dikirim.
6. Hitung `remaining_before` dari DB.
7. Bentuk header:
   - `x-downloads-remaining = max(0, remaining_before - 1)`
   - `x-downloads-limit = daily_limit`
   - forward `content-type`, `content-length`, `content-disposition`, `content-encoding` jika ada.
8. Return `StreamingResponse` dengan generator `stream_body()`.
9. Generator:
   - `async for chunk in response.aiter_raw(): yield chunk`
   - jika exception (`CancelledError`, `httpx.HTTPError`, `OSError`) → re-raise.
   - jika selesai normal → panggil `record_download_in_new_session` di thread.
   - `finally` → tutup response dan client.
10. `BackgroundTask(cleanup)` menutup body iterator dan client.

Karakteristik:

- Tidak ada dukungan HTTP Range/partial content dari aplikasi.
- Tidak ada penggantian nama file; `Content-Disposition` upstream diteruskan apa adanya.
- Status response mengikuti upstream (200) setelah validasi.
- Jika client memutus koneksi di tengah stream, generator menerima exception dan **download tidak dicatat**.
- Jika pencatatan DB gagal, response tetap sukses; error hanya di-log.
- Jika upstream gagal di tengah stream, koneksi response terputus; status HTTP sudah terkirim.
- Pencatatan kuota terjadi setelah body selesai, sehingga user dapat memulai beberapa download paralel sebelum salah satu tercatat.

**Implikasi Vercel:** `BackgroundTask` dan pekerjaan setelah response tidak dapat diandalkan di serverless. README Rust sudah memperingatkan agar tidak memakai `tokio::spawn` untuk pekerjaan pasca-response. Strategi yang disarankan:

- Catat download **sebelum** atau **saat** stream dimulai (mengubah semantik), atau
- Bungkus stream dan catat pada event selesai, tetapi pastikan platform mendukung streaming sampai selesai, atau
- Gunakan mekanisme eksternal (queue/cron) jika pencatatan setelah stream benar-benar diperlukan.

Pilihan ini perlu keputusan produk (lihat `UNRESOLVED-08`).

### 10.2 Depot (`GET /api/depot/{depot_id}/{manifest_id}`)

- Tidak memakai user session, guild, atau quota.
- API key depot berasal dari header client dan diteruskan sebagai query upstream.
- Stream raw dengan timeout 60 dan follow redirects.
- Forward empat header yang sama.
- `BackgroundTask(client.aclose)`.
- Tidak ada pencatatan download.
- Cabang `ValueError` tidak pernah tercapai.

### 10.3 Perbedaan yang harus dijaga di Rust

| Aspek | Python | Rust yang disarankan |
|---|---|---|
| Body | `aiter_raw()` byte mentah | `reqwest::Response::bytes_stream()` tanpa decompression |
| Client close | `aclose()` di `finally` + background | Drop stream/response; gunakan guard |
| Forward header | case-insensitive, hanya jika ada | Salin nilai header dan set ke response |
| Status code | upstream `response.status_code` | `StatusCode::from_u16` |
| Content-Length | diteruskan | Pastikan tidak bertentangan dengan body stream |
| Client disconnect | generator exception, tidak mencatat | Stream wrapper harus mendeteksi drop/error |
| Pencatatan | setelah iterasi normal | diputuskan: sebelum/akhir stream/queue |
| Background cleanup | `BackgroundTask` | jangan andalkan task pasca-response di Vercel |

---

## 11. Environment variables

### 11.1 Variabel yang dibaca dari environment

| Nama | Wajib | Default | Dipakai oleh | Catatan |
|---|---:|---|---|---|
| `DATABASE_URL` | Ya (praktis) | Tidak ada | `database.py` | Format SQLAlchemy, contoh dialek `postgresql+psycopg2://...`. Di Rust harus dinormalisasi ke URL SQLx/Postgres. Nilai aktual redacted. |
| `ALLOWED_ORIGINS` | Tidak | `""` → `["*"]` | `config.py`, CORS | CSV; item di-`strip()`, item kosong dibuang. |
| `ADMIN_API_KEY` | Tidak | `None` | login, `verify_admin_key`, response login | Jika None, endpoint admin selalu 401; login dengan kredensial valid dapat 500 karena response model. |
| `ADMIN_USERNAME` | Tidak | `None` | `verify_admin_credentials` | Jika diisi bersama password, memakai kredensial ini, bukan API key. |
| `ADMIN_PASSWORD` | Tidak | `None` | `verify_admin_credentials` | Sama seperti di atas. |
| `DISCORD_CLIENT_ID` | Tidak | `""` | OAuth | Kosong → login 503. |
| `DISCORD_CLIENT_SECRET` | Tidak | `""` | OAuth | Kosong → login 503. |
| `DISCORD_REDIRECT_URI` | Tidak | `""` | OAuth | Kosong → login 503; harus cocok dengan URL callback deployment. |
| `FRONTEND_URL` | Tidak | `http://localhost:5173` | callback redirect | Base URL; trailing slash di-`rstrip("/")`. |
| `DOWNLOAD_DAILY_LIMIT` | Tidak | `3` | default daily limit | Parsing int; nilai invalid → default. |
| `SESSION_TTL_DAYS` | Tidak | `7` | session expiry | Parsing int; nilai invalid → default. |

`_int_env` menangani `None`, string kosong, dan nilai non-integer dengan fallback default.

### 11.2 Konstanta hardcoded (bukan environment variable)

| Konstanta | Nilai | Dipakai |
|---|---|---|
| `DISCORD_AUTHORIZE_URL` | `https://discord.com/oauth2/authorize` | login |
| `DISCORD_TOKEN_URL` | `https://discord.com/api/oauth2/token` | callback |
| `DISCORD_USER_URL` | `https://discord.com/api/users/@me` | callback |
| `DISCORD_MEMBER_URL` | `https://discord.com/api/users/@me/guilds/{guild_id}/member` | callback |
| `HUBCAP_API` | `https://hubcapmanifest.com/api/v1` | status game |
| `RYUU2_REFERER` | `https://generator.ryuu.lol` | manifest ryuu |
| `RYUU2_USAGE_URL` | `https://generator.ryuu.lol/api/download_count/1191376767169085453` | admin usage |
| `RYUU2_USAGE_LIMIT` | `50` | admin usage |
| `HUBCAP_MANIFEST_API` | `https://hubcapmanifest.com/api/v1/manifest/{app_id}` | manifest hubcap |
| `RYUU_MANIFEST_API` | `https://generator.ryuu.lol/download?appid={app_id}&file_type=manifest` | manifest ryuu |
| `MANIFESTHUB2_MANIFEST_API` | `https://codeload.github.com/SSMGAlt/ManifestHub2/zip/refs/heads/{app_id}` | manifest ManifestHub2 |
| `MANIFESTHUB2_DEPOT_API` | `https://api.manifesthub2.filegear-sg.me/manifest?apikey={manifesthub2_depot_apikey}&depotid={depot_id}&manifestid={manifest_id}` | depot |
| `OAUTH_STATE_TTL_MINUTES` | `10` (di service) | state expiry |
| `library-stats` URL | `https://hubcapmanifest.com/api/library-stats` | library stats |
| Hubcap user stats URL | `https://hubcapmanifest.com/api/v1/user/stats` | admin usage |

### 11.3 Catatan konfigurasi Rust

- Production: baca dari environment Vercel; jangan memuat `.env` yang ikut ter-deploy.
- Local: `dotenvy` boleh dipakai, tetapi jangan commit `.env`.
- Nilai `DATABASE_URL` harus diubah dari format SQLAlchemy (`postgresql+psycopg2://`) ke format yang diterima SQLx (`postgres://` atau `postgresql://`). Jika ada parameter SSL, pastikan kompatibel.
- Konstanta upstream sebaiknya tetap hardcoded di `config.rs` agar perilaku sama, atau dipindah ke env jika ingin lebih fleksibel (keputusan produk).
- Secret `ADMIN_*`, `DISCORD_CLIENT_SECRET`, `DATABASE_URL`, dan cookie/API key di `app_settings` harus diperlakukan sebagai secret; jangan pernah log nilainya.

---

## 12. Pemetaan modul Python ke modul Rust

### 12.1 Pemetaan file/modul

| Python | Rust target | Tanggung jawab Rust |
|---|---|---|
| `main.py` | `src/lib.rs`, `src/app.rs` | Membuat `Router`, layer CORS/trace/timeout, mount routes, root, fallback, state. |
| `app/config.py` | `src/config.rs` | `Config` dari env, konstanta upstream, parsing int, validasi startup. |
| `app/database.py` | `src/db/mod.rs` | `PgPool` (atau koneksi per request), helpers transaksi, health check. |
| `app/dependencies.py` | `src/extractors/auth.rs`, `src/services/settings.rs`, `src/services/hubcap.rs`, `src/db/health.rs` | Pecah sesuai tanggung jawab; jangan buat satu modul "dependencies" besar. |
| `app/limiter.py` | `src/middleware/rate_limit.rs` | Rate limiter per-IP untuk login dan depot. |
| `app/models.py` | `src/db/models.rs` | Struct `FromRow`/`sqlx::Type`, mapping kolom. |
| `app/schemas.py` | `src/dto/*.rs` | Struct request/response + validasi serde. |
| `app/routers/admin_router.py` | `src/routes/admin.rs` + `src/services/admin.rs` | Handler admin; query dashboard/users/reset; settings; proxy usage. |
| `app/routers/api_router.py` | `src/routes/api.rs` + `src/services/manifest.rs` + `src/services/depot.rs` | Health, status, manifest, depot, library stats. |
| `app/routers/auth_router.py` | `src/routes/auth.rs` + `src/services/auth.rs` | Login redirect, callback, me, logout. |
| `app/services/auth_service.py` | `src/services/auth.rs`, `src/services/discord.rs`, `src/services/quota.rs` | OAuth, user upsert, session, quota, avatar. |
| `app/services/authorization_service.py` | `src/services/authorization.rs` | Getter key/cookie dari settings. |
| `app/services/setting_service.py` | `src/services/settings.rs` | Parsing setting Discord/role, daily limit. |
| `app/services/manifest_service.py` | `src/services/manifest.rs` | Stream 3 source manifest. |
| `app/services/depot_service.py` | `src/services/depot.rs` | Stream depot. |
| `.env` | environment + `src/config.rs` | Konfigurasi runtime. |

### 12.2 Pemetaan fungsi penting

| Python | Rust |
|---|---|
| `get_db` | `AppState.db` / `PgPool`; handler mengambil `&PgPool` atau extractor `Db`. |
| `get_bearer_token` | `AuthBearer` extractor (`FromRequestParts`), return 401 dengan `WWW-Authenticate`. |
| `get_current_user` | `CurrentUser` extractor: query session + join user, cek expiry, hapus expired. |
| `verify_admin_key` | `AdminKey` extractor; missing header harus 422 (custom rejection) agar mirip FastAPI. |
| `verify_admin_credentials` | `services::admin::verify_credentials`; gunakan `subtle::ConstantTimeEq`. |
| `get_setting` / `set_setting` | `db::settings::{get,set}`; gunakan `INSERT ... ON CONFLICT` atau transaksi. |
| `get_hubcap_game_status` | `services::hubcap::get_game_status`. |
| `get_hubcap_library_stats` | `services::hubcap::get_library_stats`. |
| `database_is_reachable` | `db::health::ping` dengan `SELECT 1`. |
| `create_oauth_state` | `services::auth::create_oauth_state`; generate random, insert. |
| `consume_oauth_state` | Transaksi `DELETE ... RETURNING expires_at` atau select+delete. |
| `exchange_code_for_user` | `services::discord::exchange_code`. |
| `fetch_guild_member` | `services::discord::fetch_member`. |
| `upsert_user` | `db::users::upsert`; pertimbangkan `ON CONFLICT (discord_id) DO UPDATE`. |
| `create_user_session` | `db::sessions::create`. |
| `get_user_by_token` | `db::sessions::find_valid` + join user. |
| `delete_session` | `db::sessions::delete`. |
| `downloads_today` | `db::downloads::count_today`. |
| `record_download_in_new_session` | `db::downloads::insert` dengan pool; stream wrapper. |
| `avatar_url` | `services::auth::avatar_url`; parsing u64 dan shift. |
| `build_user_response` | `dto::auth::UserResponse::from_user_and_quota`. |
| `get_user_role_ids` | `services::settings::parse_role_ids`. |
| `get_discord_role_limits` | `services::settings::parse_role_limits`. |
| `daily_limit_for_role_ids` | `services::settings::resolve_limit`. |
| `daily_limit_for_user` | `services::quota::daily_limit_for_user`. |
| `stream_manifest` / `stream_depot` | `services::manifest::open_stream` / `services::depot::open_stream`. |
| `_frontend_redirect` | `services::auth::frontend_redirect` dengan `url::Url` + fragment. |
| `_day_start` | `chrono::Utc::now().date_naive().and_hms_opt(0,0,0)` → `DateTime<Utc>`. |
| `_serialize_user` | `dto::admin::AdminUser::from`. |
| `_role_settings` | `services::settings::load_role_settings`. |

### 12.3 Rancangan struktur project Rust

```
src/
├── lib.rs                  # pub fn app() -> Router, mount semua route + layer
├── app.rs                  # AppState, router builder, fallback
├── config.rs               # Config::from_env(), konstanta upstream
├── error.rs                # AppError + IntoResponse ({"detail": ...})
├── state.rs                # AppState { db: PgPool, http: HttpClient, limiter, config }
├── dto/
│   ├── mod.rs
│   ├── admin.rs            # AdminLoginRequest/Response, settings DTO, admin user
│   ├── auth.rs             # DiscordUserResponse
│   └── api.rs              # health, usage, error helper
├── db/
│   ├── mod.rs              # pool init, ping, transaksi
│   ├── models.rs           # AppSetting, User, UserSession, DownloadRecord, OAuthState
│   ├── settings.rs         # get/set setting
│   ├── users.rs            # find/upsert/list/count
│   ├── sessions.rs         # create/find/delete
│   └── downloads.rs        # count/insert/delete
├── routes/
│   ├── mod.rs
│   ├── root.rs
│   ├── admin.rs
│   ├── auth.rs
│   └── api.rs
├── services/
│   ├── mod.rs
│   ├── auth.rs             # OAuth flow, user, session, avatar
│   ├── discord.rs          # Discord HTTP
│   ├── authorization.rs    # key/cookie getter
│   ├── settings.rs         # parsing Discord/role
│   ├── quota.rs            # daily limit
│   ├── manifest.rs         # 3 source manifest
│   ├── depot.rs            # depot
│   └── hubcap.rs           # status, library, usage
├── extractors/
│   ├── mod.rs
│   ├── bearer.rs           # Authorization: Bearer
│   ├── current_user.rs     # session -> user
│   └── admin_key.rs        # X-API-Key
└── middleware/
    ├── mod.rs
    └── rate_limit.rs       # login + depot limiter
```

Catatan desain:

- Gunakan **extractor** untuk auth, bukan middleware global, agar endpoint publik tidak terpengaruh dan error 401/422 dapat dikustomisasi per route.
- `AppState` harus `Clone` dan menyimpan `PgPool`, `reqwest::Client` (bisa beberapa client dengan konfigurasi redirect berbeda), `Config`, dan limiter.
- Pisahkan `reqwest::Client` untuk:
  - OAuth/Discord (redirect none, timeout 30),
  - Hubcap status/library/usage (redirect none, timeout 30),
  - manifest/depot (redirect follow, timeout 60, **tanpa decompression**).
- Handler streaming mengembalikan `Response<Body>` dengan `Body::from_stream` dan header yang disalin.
- Jangan menaruh DDL di `main`/`app()`; migration dijalankan terpisah.

---

## 13. Dependency Rust yang dibutuhkan

> Ini rekomendasi, bukan perubahan `Cargo.toml` saat ini. Versi perlu dicek kompatibilitasnya dengan toolchain Vercel.

### 13.1 Rekomendasi utama

| Kebutuhan | Crate | Fitur | Alasan/catatan |
|---|---|---|---|
| Web framework | `axum` 0.8 | – | Sudah dipakai project. |
| Async runtime | `tokio` 1 | `full` | Sudah dipakai; bisa dipersempit (`rt-multi-thread`, `macros`, `net`, `signal`). |
| Middleware/util | `tower` 0.5 | – | Sudah ada; untuk `ServiceBuilder`. |
| CORS/trace/timeout | `tower-http` 0.6 | `cors`, `trace`, `timeout` | Ganti middleware CORS Starlette; trace untuk observability. |
| Rate limiting | `tower-governor` (versi yang kompatibel Axum 0.8) atau `governor` + `dashmap` | – | Meniru 5/menit per IP. Perlu verifikasi API/versi. |
| Serialization | `serde` 1 | `derive` | DTO request/response. |
| JSON | `serde_json` 1 | – | Sudah ada; parsing settings/upstream. |
| Database | `sqlx` 0.8 | `runtime-tokio-rustls`, `postgres`, `chrono`, `macros` (untuk derive `FromRow`), `migrate` (opsional) | Async, cocok dengan Axum. Gunakan `sqlx::query` runtime, bukan `query!` compile-time, agar build Vercel tidak butuh DB. |
| Waktu | `chrono` 0.4 | `serde` | `DateTime<Utc>`, `TIMESTAMPTZ`. |
| HTTP client | `reqwest` 0.12 | `rustls-tls`, `stream`, `json`; **tanpa** `gzip`/`brotli`/`deflate` | Streaming raw, redirect policy per client. |
| Stream utility | `futures-util` 0.3 | – | Map/filter stream, wrapper pencatatan download. |
| Bytes | `bytes` 1 | – | Body chunk. |
| HTTP types | `http` 1 | – | `HeaderMap`, `StatusCode`. |
| Error | `thiserror` 2 | – | `AppError` internal. |
| Logging | `tracing` 0.1, `tracing-subscriber` 0.3 | `env-filter` | Ganti `logging`. |
| Local env | `dotenvy` 0.15 | – | Hanya local/dev; production pakai env platform. |
| Random token | `rand` 0.8/0.9 | – | Ganti `secrets.token_urlsafe`. |
| Base64 URL-safe | `base64` 0.22 | – | Encode random bytes. |
| Constant-time compare | `subtle` 2 | – | Ganti `secrets.compare_digest`. |
| URL/fragment | `url` 2 | – | Membangun OAuth URL dan redirect fragment. |
| Vercel runtime | `vercel_runtime` 2.4 | `axum` | Sudah ada. |

### 13.2 Opsional

| Kebutuhan | Crate | Catatan |
|---|---|---|
| Validasi DTO | `validator` atau `garde` | Untuk mempertahankan aturan min length/`>= 0`; tetap perlu custom rejection agar status 422. |
| OpenAPI | `utoipa` + `utoipa-swagger-ui` | Jika `/docs`/`openapi.json` harus tetap tersedia. |
| Request ID | `tower-http` `request-id` | Observability. |
| Testing HTTP | `wiremock` atau `httpmock` | Mock Discord/Hubcap/Ryuu/ManifestHub2. |
| Test DB | `sqlx::test` / `testcontainers` | Integration test dengan PostgreSQL. |
| Serialization query | `serde_urlencoded` | Untuk form OAuth jika tidak memakai `reqwest::form`. |

### 13.3 Yang tidak dibutuhkan

- JWT crate (`jsonwebtoken`): token lama opaque, bukan JWT. Jangan menambah JWT kecuali memutuskan mengubah format token.
- ORM penuh (Diesel/SeaORM): bisa dipakai, tetapi SQLx lebih dekat ke query aktual dan lebih ringan untuk migrasi ini.
- `sha2`/password hashing: admin memakai API key/password dari env, bukan tabel password.
- Multipart: tidak ada upload.

---

## 14. Rencana implementasi bertahap

| Fase | Fokus | Output |
|---|---|---|
| 0 | Bekukan kontrak | Daftar endpoint, contoh request/response, keputusan unresolved, test matrix. |
| 1 | Skeleton | `Config`, `AppState`, `AppError`, root, health, CORS, tracing. |
| 2 | Database | Struct model, query settings/user/session/download, health check, migration/verification. |
| 3 | Admin | Login, auth extractor `X-API-Key`, dashboard, users, reset, settings source/Discord. |
| 4 | Auth | Discord OAuth login/callback, state, upsert user, session, `/me`, logout, avatar. |
| 5 | External proxy | Hubcap status/library/usage, Ryuu usage, error mapping. |
| 6 | Streaming | Manifest 3 source, depot, header forwarding, raw body, pencatatan download. |
| 7 | Hardening | Rate limit, timeout, CORS, logging, secret handling, input compatibility. |
| 8 | Parity test | Test per endpoint, auth matrix, error/status, streaming, quota, concurrency. |
| 9 | Cutover | Deploy staging, shadow traffic, verifikasi DB, switch frontend, monitor. |

---

## 15. Potensi masalah selama migrasi

| # | Risiko | Dampak | Mitigasi |
|---|---|---|---|
| 1 | Streaming + pencatatan setelah response di Vercel | Kuota tidak tercatat / download tidak terhitung; perilaku berbeda dari FastAPI | Putuskan kapan mencatat; test streaming di Vercel; jangan andalkan task pasca-response. |
| 2 | Schema tanpa migration tool | Salah schema, insert gagal, data lama rusak | Buat baseline migration/verification; jangan `create_all` buta; uji terhadap salinan DB production. |
| 3 | Timestamp client-side default | INSERT Rust gagal `NOT NULL` atau waktu tidak konsisten | Isi `created_at`/`updated_at`/`last_login_at`/`expires_at` eksplisit; atau tambah `DEFAULT now()` dengan migration. |
| 4 | SQLx compile-time query | Build Vercel gagal karena tidak ada DB saat compile | Gunakan query runtime (`sqlx::query`) atau `.sqlx` offline; jangan `query!` tanpa offline data. |
| 5 | Connection pooling vs `NullPool` | Kehabisan koneksi Supabase / latency / idle connection | Konfigurasi `PgPool` kecil, `idle_timeout`, `max_lifetime`; pahami mode pooler (session vs transaction). |
| 6 | Perbedaan status/body error | Frontend gagal menangani error | Custom `IntoResponse` untuk `{"detail": ...}`; petakan 422/401/404/405; test kontrak. |
| 7 | Validasi query/path/header | FastAPI 422 vs Axum 400/415 | Custom extractor/rejection; validasi manual enum `source`; test missing header. |
| 8 | Trailing slash dan route fallback | Request frontend 404/307 berbeda | Tambah normalisasi/trailing-slash policy; fallback 404 JSON. |
| 9 | Raw content encoding | File rusak jika body didekompresi tetapi header lama diteruskan | Nonaktifkan auto-decompression; forward header apa adanya; test zip/gzip. |
| 10 | Redirect policy | Upstream redirect tidak diikuti/diikuti secara berbeda | Client terpisah: none untuk OAuth/status/library, follow untuk manifest/depot. |
| 11 | Rate limiting per-instance | Limit tidak efektif di serverless; IP salah | Gunakan store bersama (Redis/Upstash) atau terima limit per-instance; ekstrak IP dari header proxy dengan benar. |
| 12 | Quota race | User bisa melebihi limit dengan request paralel | Transaksi/lock/atomic check; atau terima perilaku lama dan dokumentasikan. |
| 13 | Guild/role stale | User yang join/keluar guild tidak terdeteksi sampai login ulang | Pertahankan perilaku; jika ingin real-time, perlu refresh token/role sync (perubahan scope). |
| 14 | Secret di `.env` | Kebocoran kredensial | Rotasi semua secret; gunakan secret manager; jangan salin nilai ke log/dokumen. |
| 15 | Admin key disimpan client | XSS/theft API key | Pertimbangkan session admin/httpOnly cookie; tetapi itu perubahan kontrak. |
| 16 | Session token plaintext | DB leak = session takeover | Pertimbangkan hash token; perubahan schema/kontrak. |
| 17 | Upstream tidak tersedia | 500 vs 502 tidak konsisten | Samakan mapping; tambah timeout/retry/circuit breaker jika diinginkan. |
| 18 | Body non-JSON pada error Hubcap usage | `.json()` melempar exception → 500 | Tangani parse error; tentukan apakah mau 502. |
| 19 | Ukuran response / durasi Vercel | Stream file besar/timeout | Cek limit Vercel; `maxDuration`; pertimbangkan object storage/redirect. |
| 20 | Rust edition 2024 / build Vercel | Build gagal | Pastikan toolchain stable terbaru; uji `vercel build`/deploy; pin toolchain jika perlu. |
| 21 | CORS wildcard + credentials | Browser menolak kombinasi | Tiru logika `allow_credentials = origins non-empty`; test preflight. |
| 22 | Perbedaan format ISO timestamp | Parser frontend gagal / format berubah | Gunakan formatter eksplisit untuk meniru `+00:00` vs `Z`; test. |
| 23 | Tidak ada test lama | Regresi tidak terdeteksi | Buat parity/integration test sebelum cutover. |
| 24 | `/api/admin/users` tanpa pagination | Memory/latency saat user banyak | Pertahankan dulu; tambah pagination hanya jika disetujui (breaking change). |
| 25 | FastAPI auto-docs | Consumer/docs hilang | Sediakan OpenAPI/Swagger jika dibutuhkan. |
| 26 | Error body upstream arbitrary | Detail bisa string/objek/array | Gunakan `serde_json::Value` agar tidak gagal serialisasi. |
| 27 | Cookie/API key kosong menjadi `"None"` | Perilaku upstream tidak terduga | Putuskan apakah mempertahankan bug atau memperbaiki; test. |
| 28 | Depot API key di query tanpa encoding | URL rusak untuk key khusus | Gunakan `url` query builder atau pertahankan perilaku; dokumentasikan. |
| 29 | Logging PII/secret | Data sensitif bocor ke log | Redaksi header `Authorization`, `Cookie`, `X-API-Key`, URL depot. |
| 30 | Migration rollback | Tidak bisa kembali cepat | Siapkan rollback plan, feature flag, dan DB backup sebelum cutover. |

---

## 16. Unresolved — perlu keputusan/verifikasi

| ID | Pertanyaan | Mengapa penting |
|---|---|---|
| UNRESOLVED-01 | Schema aktual database production (nama index/constraint, tipe sequence, kolom legacy, apakah ada tabel lain) | DDL di §6 hanya inferensi dari model; migration harus cocok dengan DB nyata. |
| UNRESOLVED-02 | Apakah frontend/consumer bergantung pada `/docs`, `/redoc`, `/openapi.json`? | Menentukan apakah perlu `utoipa`/Swagger. |
| UNRESOLVED-03 | Apakah frontend bergantung pada bentuk error validasi 422 FastAPI, pesan error spesifik, dan redirect trailing slash 307? | Kompatibilitas kontrak HTTP. |
| UNRESOLVED-04 | Di mana backend lama di-deploy dan apakah streaming/`BackgroundTask` benar-benar berjalan? | Menentukan strategi pencatatan download dan streaming di Rust/Vercel. |
| UNRESOLVED-05 | Apakah bug/quirk lama harus dipertahankan? Contoh: pesan ryuu "Hubcap API key...", `Bearer None`, `Cookie: None`, `ValueError` depot yang dead, login 500 saat `ADMIN_API_KEY` kosong. | Menentukan apakah migrasi 1:1 atau sekalian memperbaiki. |
| UNRESOLVED-06 | Algoritma/window rate limit yang diinginkan dan apakah perlu shared store | SlowAPI default in-memory; serverless butuh keputusan arsitektur. |
| UNRESOLVED-07 | Bagaimana IP client ditentukan di balik Vercel/proxy? | Rate limit per IP. |
| UNRESOLVED-08 | Kapan `download_records` harus dicatat: sebelum stream, setelah stream sukses, atau saat response selesai? Bagaimana jika client disconnect? | Menentukan kuota dan integritas data. |
| UNRESOLVED-09 | Apakah depot download seharusnya tercatat/kena kuota? Saat ini tidak. | Bisa jadi bug atau memang by design. |
| UNRESOLVED-10 | Apakah source `ryuu` masih dipakai dan apakah cookie-nya valid? | Menentukan prioritas test dan apakah source dipertahankan. |
| UNRESOLVED-11 | Format token/session: tetap opaque plaintext atau di-hash? | Keamanan vs kompatibilitas. |
| UNRESOLVED-12 | Apakah admin key harus tetap dikembalikan ke client dan disimpan di frontend? | Keamanan admin. |
| UNRESOLVED-13 | Apakah perlu pagination/filter di `/api/admin/users`? | Performance dan kontrak. |
| UNRESOLVED-14 | Apakah role/guild harus di-refresh tanpa login ulang? | Perubahan scope OAuth dan beban API Discord. |
| UNRESOLVED-15 | Mode koneksi Supabase (session/transaction pooler), SSL, dan batas koneksi | Konfigurasi SQLx dan stabilitas. |
| UNRESOLVED-16 | Apakah response upstream Hubcap/Ryuu/ManifestHub2 punya kontrak yang stabil? | Endpoint proxy meneruskan JSON/byte apa adanya; test perlu fixture. |
| UNRESOLVED-17 | Apakah `ALLOWED_ORIGINS` production berisi origin spesifik? | CORS credentials/preflight. |
| UNRESOLVED-18 | Apakah ada job/cron pembersih `user_sessions`/`oauth_states`? | Saat ini tidak ada; tabel dapat menumpuk. |
| UNRESOLVED-19 | Apakah perlu dukungan `HEAD`, `Range`, atau cache untuk download? | Saat ini tidak ada. |
| UNRESOLVED-20 | Apakah nilai `.env` yang ada masih dipakai di production? | Jika ya, rotasi wajib; jika tidak, dokumentasikan environment sebenarnya. |

---

## 17. Checklist parity sebelum cutover

### 17.1 Endpoint dan auth

- [ ] `GET /` → 200 `{"info":"OK"}`.
- [ ] `GET /api/health` → 200/503 dengan bentuk yang sama.
- [ ] Admin login benar/salah, body invalid, rate limit 429.
- [ ] Semua endpoint admin: header hilang (422), key salah (401), key benar (200).
- [ ] Discord login 302/503.
- [ ] Callback: sukses, `error`, `missing_code`, `invalid_state`, `oauth_failed`.
- [ ] `/api/auth/me` dengan token valid/expired/tidak ada.
- [ ] Logout dengan token valid/tidak ada/format salah.
- [ ] `/api/status/{app_id}` untuk 200/404/401/403/500.
- [ ] `/api/manifest/{app_id}` untuk ketiga source, 401, 403, 404, 429, 502.
- [ ] `/api/depot/...` header hilang (422), 200, 404, 502, 429.
- [ ] `/api/library-stats` 200/404/status lain.

### 17.2 Data dan kuota

- [ ] User baru dibuat dengan timestamp benar.
- [ ] User existing di-update tanpa mengubah `created_at`.
- [ ] Session expiry tepat setelah `SESSION_TTL_DAYS`.
- [ ] Session expired dihapus saat dipakai.
- [ ] OAuth state hanya bisa dipakai sekali dan expiry 10 menit.
- [ ] Roles JSON tersimpan sorted unique.
- [ ] Daily limit default, role tunggal, multi-role (tertinggi), role tidak cocok.
- [ ] Reset hanya menghapus record hari ini.
- [ ] Download sukses tercatat; download gagal/client disconnect tidak tercatat (sesuai keputusan).
- [ ] Guild gate hanya aktif jika `discord_guild_id` diset.

### 17.3 Streaming dan integrasi

- [ ] Body file identik byte-per-byte (termasuk encoding).
- [ ] `Content-Type`, `Content-Length`, `Content-Disposition`, `Content-Encoding` diteruskan.
- [ ] `x-downloads-remaining` dan `x-downloads-limit` benar.
- [ ] Redirect upstream diikuti untuk manifest/depot dan tidak diikuti untuk status/library/OAuth.
- [ ] Timeout 30/60 detik sesuai endpoint.
- [ ] Upstream error sebelum stream dipetakan ke status yang benar.
- [ ] Upstream error di tengah stream tidak crash server.
- [ ] Header sensitif tidak muncul di log.

### 17.4 Infrastruktur

- [ ] Build Rust di Vercel berhasil tanpa akses DB saat compile.
- [ ] Migration/verifikasi schema berjalan aman.
- [ ] Tidak ada DDL otomatis yang tidak diinginkan.
- [ ] Pool DB tidak menghabiskan koneksi.
- [ ] Rate limit berfungsi sesuai keputusan.
- [ ] CORS preflight dari origin production berhasil.
- [ ] Secret production berasal dari secret manager.
- [ ] Rollback plan dan backup DB tersedia.

---

## 18. Rekomendasi keputusan awal

Sebelum implementasi dimulai, minimal putuskan:

1. **Target deployment**: Vercel Functions (sesuai project saat ini) atau container long-running. Jika Vercel, streaming/pencatatan download harus diuji lebih dulu.
2. **Strategi schema**: SQLx migration vs verifikasi schema vs DDL idempotent.
3. **Tingkat kompatibilitas**: 1:1 dengan semua quirk, atau perbaikan yang disetujui (error message, `None` headers, depot quota).
4. **Semantik kuota**: kapan download dicatat dan bagaimana client disconnect.
5. **Rate limiting**: in-memory per-instance atau shared store.
6. **Token/session**: tetap opaque plaintext atau di-hash.
7. **OpenAPI/docs**: perlu atau tidak.
8. **Secret**: rotasi dan sumber konfigurasi production.

---

## 19. File yang dibaca

### 19.1 Source FastAPI

- `OldFastAPIBackend/main.py`
- `OldFastAPIBackend/requirements.txt`
- `OldFastAPIBackend/.env` (hanya nama variabel; nilai tidak disalin)
- `OldFastAPIBackend/.gitignore`
- `OldFastAPIBackend/app/config.py`
- `OldFastAPIBackend/app/database.py`
- `OldFastAPIBackend/app/dependencies.py`
- `OldFastAPIBackend/app/limiter.py`
- `OldFastAPIBackend/app/models.py`
- `OldFastAPIBackend/app/schemas.py`
- `OldFastAPIBackend/app/routers/admin_router.py`
- `OldFastAPIBackend/app/routers/api_router.py`
- `OldFastAPIBackend/app/routers/auth_router.py`
- `OldFastAPIBackend/app/services/auth_service.py`
- `OldFastAPIBackend/app/services/authorization_service.py`
- `OldFastAPIBackend/app/services/depot_service.py`
- `OldFastAPIBackend/app/services/manifest_service.py`
- `OldFastAPIBackend/app/services/setting_service.py`

### 19.2 Project Rust yang sudah ada

- `Cargo.toml`
- `src/lib.rs`
- `api/index.rs`
- `examples/dev-server.rs`
- `vercel.json`
- `Readme.MD`
- `.gitignore`
- `.vercelignore`

### 19.3 Catatan

Tidak ditemukan file Python lain di luar `OldFastAPIBackend/` selain `scripts/responsetime.py` (script benchmark eksternal, bukan bagian backend). Tidak ditemukan test, Alembic, Dockerfile, atau konfigurasi deployment Python di repository.

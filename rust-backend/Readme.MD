# DXv2Tools Backend (Rust)

Rewrite backend DXv2Tools dengan Rust + [Axum](https://github.com/tokio-rs/axum), di-deploy sebagai
[Vercel Functions](https://vercel.com/docs/functions) memakai runtime Rust native (`vercel_runtime` 2.x).

## Struktur project

```
api/index.rs           # Entry point Vercel Function (adapter VercelLayer)
examples/dev-server.rs # HTTP server biasa untuk development lokal
src/lib.rs             # API_PREFIX + re-export app()
src/app.rs             # Router Axum, CORS, fallback 404/405
src/config.rs          # Env + konstanta upstream + normalisasi DATABASE_URL
src/state.rs           # AppState: DB pool, HTTP client, rate limiter
src/error.rs           # AppError dengan bentuk body FastAPI
src/validation.rs      # Validasi request meniru Pydantic/FastAPI 422
src/python.rs          # Semantik bool/str/int/isoformat Python
src/db/                # Query runtime SQLx (tanpa query! / DDL)
src/dto/               # Bentuk response JSON
src/services/          # Auth, Discord, Hubcap, manifest, depot, kuota
src/extractors/        # Bearer, current user, admin key
src/middleware/        # Rate limit in-memory
src/routes/            # root, auth, admin, api
migrations/            # SQL baseline manual (tidak dijalankan otomatis)
tests/http_contract.rs # Test kontrak HTTP tanpa database
Cargo.toml             # Dependency + [[bin]] "api"
```

Service ini didaftarkan sebagai `rust-backend` di `vercel.json` root project dan
diekspos di prefix `/rust-api`:

```
/rust-api, /rust-api/*  -> service "rust-backend" (semua path -> function index)
/api/*                  -> service "backend" (FastAPI)
/*                      -> service "frontend" (Vite SPA)
```

Service Rust **wajib** mendeklarasikan `entrypoint` + `routes`:

```json
"rust-backend": {
  "root": "rust-backend",
  "entrypoint": "api/index.rs",
  "routes": [
    {
      "src": "/(.*)",
      "dest": "/index",
      "transforms": [
        { "type": "request.path", "op": "set", "args": "/$1" }
      ]
    }
  ]
}
```

Tanpa `entrypoint`, Vercel tidak bisa menyimpulkan runtime service. Framework
Rust hanya terdeteksi otomatis kalau ada `Cargo.toml` **dan** `src/main.rs`;
project ini memakai `api/index.rs` + `[[bin]]`, jadi service akan jatuh ke
builder statis dan muncul sebagai **0 function** di Deployment Summary.

Di dalam service (mode `services` v2), build output Rust **selalu dinamai function
`index`**, bukan `api/index`. Function itu hanya menangani `/` (dan `/index`),
bukan catch-all. Karena itu service mendefinisikan route sendiri:

- `src: "/(.*)"` menangkap semua path yang di-route ke service.
- `dest: "/index"` mengarahkan ke function `index`.
- transform `request.path` mengembalikan path yang dibaca kode ke path asli
  (`/rust-api/...`), sehingga Axum tetap menerima URL aslinya.

Pola ini sama dengan yang dihasilkan builder FastAPI (`catch-all` + transform
`request.path`), jadi tidak bergantung pada resolusi `destination.path`.
Rewrite top-level cukup menunjuk service tanpa `path`:

```json
{ "source": "/rust-api/(.*)", "destination": { "service": "rust-backend" } }
```

Axum harus tetap men-`nest` route pada `API_PREFIX`, karena transform di atas
mengembalikan path publik apa adanya.

Prefix `/rust-api` dipakai agar tidak bertabrakan dengan catch-all frontend maupun
route `/api/*` FastAPI.

## Endpoint

Backend FastAPI tetap melayani `/api/*`. Service Rust adalah **mirror** dari
kontrak yang sama di bawah `/rust-api/api/*`:

| FastAPI | Rust (publik) |
| --- | --- |
| `GET /` | `GET /rust-api` |
| `GET /api/health` | `GET /rust-api/api/health` (alias lama: `GET /rust-api/health`) |
| `GET /api/status/{app_id}` | `GET /rust-api/api/status/{app_id}` |
| `GET /api/manifest/{app_id}` | `GET /rust-api/api/manifest/{app_id}` |
| `GET /api/depot/{depot_id}/{manifest_id}` | `GET /rust-api/api/depot/{depot_id}/{manifest_id}` |
| `GET /api/library-stats` | `GET /rust-api/api/library-stats` |
| `POST /api/admin/login` | `POST /rust-api/api/admin/login` |
| `GET /api/admin/dashboard` | `GET /rust-api/api/admin/dashboard` |
| `GET /api/admin/users` | `GET /rust-api/api/admin/users` |
| `POST /api/admin/users/{user_id}/reset-downloads` | `POST /rust-api/api/admin/users/{user_id}/reset-downloads` |
| `GET/PUT /api/admin/settings/source` | `GET/PUT /rust-api/api/admin/settings/source` |
| `GET/PUT /api/admin/settings/discord` | `GET/PUT /rust-api/api/admin/settings/discord` |
| `GET /api/admin/hubcap/usage` | `GET /rust-api/api/admin/hubcap/usage` |
| `GET /api/admin/ryuu/usage` | `GET /rust-api/api/admin/ryuu/usage` |
| `GET /api/auth/discord/login` | `GET /rust-api/api/auth/discord/login` |
| `GET /api/auth/discord/callback` | `GET /rust-api/api/auth/discord/callback` |
| `GET /api/auth/me` | `GET /rust-api/api/auth/me` |
| `POST /api/auth/logout` | `POST /rust-api/api/auth/logout` |

`/api/auth/discord/callback` mengarahkan browser ke `FRONTEND_URL#auth_callback=1&...`
sama seperti versi Python (token di fragment, error sebagai `error=...`).

## Perilaku dan kompatibilitas

Implementasi Rust sengaja mempertahankan perilaku backend lama, termasuk quirk:

- Error HTTP memakai bentuk `{"detail": ...}`; error yang tidak tertangkap
  mengembalikan `500` plain text `Internal Server Error` (seperti Starlette).
- Validasi request meniru Pydantic v2/FastAPI 422: `loc`, `msg`, `input`, `ctx`,
  `WWW-Authenticate: Bearer` pada 401 session, `422` (bukan `401`) untuk header
  `X-API-Key` / `manifesthub2-depot-apikey` yang hilang.
- `source` manifest case-sensitive: `hubcap`, `ryuu`, `ManifestHub2` (default
  `ManifestHub2`); nilai lain → 422.
- Bila Hubcap API key belum diset, request status mengirim `Authorization: Bearer None`;
  library stats mengirim `Cookie: None`. Source `ryuu` tanpa cookie tetap
  menghasilkan pesan lama `401 Hubcap API key is not configured.`.
- Depot **tidak** memerlukan login, kuota, atau pencatatan download (sama dengan
  Python). API key ditempel mentah ke URL upstream (tanpa encoding).
- `download_records` baru dicatat setelah body manifest selesai dialirkan dengan
  sukses. Client disconnect tidak mencatat download; kegagalan insert hanya
  di-log dan tidak mengubah response yang sudah terkirim.
- Header `x-downloads-remaining` / `x-downloads-limit` dihitung setelah upstream
  mengembalikan 200, sama seperti Python.
- Rate limit admin login dan depot: 5 request/menit per IP, pesan
  `Too many requests, please try again later. (5 per 1 minute)`. Limiter
  in-memory per instance (SlowAPI juga in-memory); IP diambil dari
  `x-forwarded-for`, lalu `x-real-ip`, lalu alamat peer.
- CORS meniru `CORSMiddleware` Starlette: daftar method eksplisit (termasuk
  `QUERY`), `Access-Control-Request-Headers` digemakan, `max-age` 600 detik.
  `ALLOWED_ORIGINS` kosong → `*` tanpa credentials; selain itu origin list +
  credentials dan origin yang tidak terdaftar tidak mendapat header CORS.
  Preflight dijawab `tower-http` (body kosong, bukan `OK`, dan ada header `Allow`
  tambahan dari Axum); perbedaan ini tidak memengaruhi browser.
- Client HTTP memakai UA `python-httpx/0.29.0` agar upstream melihat header yang
  sama dengan backend Python; library stats memakai UA Chrome seperti Python.
- Manifest/depot: follow redirect maksimal 20, timeout connect/read 60 detik,
  dan **tanpa** decompression otomatis sehingga byte dan `content-encoding`
  diteruskan apa adanya.
- Semua timestamp (`created_at`, `last_login_at`, `expires_at`, `updated_at`)
  diisi eksplisit oleh aplikasi; tidak mengandalkan default database.
- Tidak ada DDL saat runtime.

## Database

Schema dikelola manual. Baseline idempotent tersedia di
`migrations/0001_baseline.sql` (dibuat dari model SQLAlchemy; verifikasi terhadap
salinan database production tetap disarankan). Jalankan sekali setelah backup:

```bash
psql "$DATABASE_URL" -f migrations/0001_baseline.sql
```

`DATABASE_URL` dinormalisasi otomatis: dialect SQLAlchemy
(`postgresql+psycopg2://`) diganti menjadi `postgresql://`, dan parameter
`pgbouncer` dibuang karena tidak dikenal SQLx. Pool bersifat lazy (tidak connect
saat cold start), maksimal 5 koneksi, `acquire_timeout` 10 detik.

## Environment

| Variable | Wajib | Keterangan |
| --- | --- | --- |
| `DATABASE_URL` | ya | PostgreSQL; format SQLAlchemy dinormalisasi otomatis |
| `ADMIN_API_KEY` | untuk admin | Key untuk header `X-API-Key` dan fallback login |
| `ADMIN_USERNAME` / `ADMIN_PASSWORD` | tidak | Bila keduanya diisi, dipakai untuk login admin |
| `ALLOWED_ORIGINS` | tidak | Daftar origin dipisah koma; kosong = `*` tanpa credentials |
| `DISCORD_CLIENT_ID` / `DISCORD_CLIENT_SECRET` / `DISCORD_REDIRECT_URI` | untuk OAuth | Bila kosong, login Discord → 503 |
| `FRONTEND_URL` | tidak | Default `http://localhost:5173` |
| `DOWNLOAD_DAILY_LIMIT` | tidak | Default `3`; dipakai bila setting DB kosong |
| `SESSION_TTL_DAYS` | tidak | Default `7` |

`.env` dimuat otomatis untuk development lokal bila file tersedia.

## Development lokal

### Sebagai server biasa (paling cepat)

```bash
cargo run --example dev-server          # http://localhost:3000/rust-api
PORT=8080 cargo run --example dev-server
```

### Sebagai Vercel Function (mirip production)

```bash
npx vercel dev                          # butuh `vercel login` sekali
```

`vercel dev` meng-compile `api/index.rs` dan menyajikannya lewat bridge runtime Vercel.

## Deploy ke Vercel

Prasyarat: Node.js + Vercel CLI, Rust stable (project ini memakai edition 2024).

Service ini adalah bagian dari deployment yang sama dengan `frontend` dan `backend`
FastAPI. Jalankan deploy dari **root repository** (tempat `vercel.json` berada), bukan
dari folder `rust-backend`.

### Via CLI

```bash
npx vercel login
npx vercel deploy --prod
```

### Via Git

1. Push repo ke GitHub/GitLab/Bitbucket.
2. Import project di dashboard Vercel.
3. Tidak perlu mengisi Framework Preset, Build Command, atau Output Directory.
   Vercel membaca `services` di `vercel.json` root. Service Rust memakai
   `entrypoint: "api/index.rs"` agar runtime Rust native (`@vercel/rust`) dipakai.

`target/` tidak perlu di-commit (sudah ada di `.gitignore`), Vercel yang melakukan build.

## Menambah endpoint

Router ada di `src/app.rs`. Endpoint mirror didaftarkan di router `api_routes`
(yang di-`nest` pada `/api`), lalu seluruh router dibungkus `nest(API_PREFIX, ...)`:

```rust
let api_routes = Router::new()
    .route("/health", get(root::health))
    .route("/contoh", get(api::contoh));

let prefixed = Router::new()
    .nest("/api", api_routes)
    .with_state(state.clone());
```

Route baru otomatis tersedia di `/rust-api/api/...` tanpa mengubah `vercel.json`.
Jangan mendaftarkan route di luar `API_PREFIX`, karena path tersebut sudah dimiliki
frontend (catch-all) atau FastAPI (`/api/*`). Jangan lupa menambahkan test kontrak di
`tests/http_contract.rs` bila endpoint baru punya perilaku validasi/routing khusus.

Perintah verifikasi lokal:

```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test --all-targets
```

Kalau butuh function terpisah (mis. `/rust-api/public`), buat file baru di `api/`,
tambahkan `[[bin]]` dengan path yang sesuai di `Cargo.toml`, lalu tambahkan rewrite
top-level baru ke function tersebut (letaknya di atas catch-all `/rust-api/(.*)`).
Catatan: di dalam service, semua entrypoint dipetakan ke function `index`; function
tambahan per file hanya berlaku kalau service dibuild sebagai project tunggal.
Hobby dibatasi 12 function per deployment, jadi untuk backend biasa
satu router + catch-all lebih efisien.

## Konfigurasi penting

| File | Isi | Keterangan |
| --- | --- | --- |
| `Cargo.toml` | `[[bin]] api = api/index.rs` | Setiap handler di `api/` wajib punya `[[bin]]` unik |
| `Cargo.toml` | `vercel_runtime = { version = "2.4", features = ["axum"] }` | Menyediakan `VercelLayer` untuk Axum |
| `vercel.json` (root) | `services["rust-backend"].root = "rust-backend"` | Mendaftarkan service Rust di deployment yang sama |
| `vercel.json` (root) | `services["rust-backend"].entrypoint = "api/index.rs"` | Wajib: memberi tahu Vercel bahwa service ini runtime Rust |
| `vercel.json` (root) | `rewrites /rust-api/(.*) -> { service: "rust-backend" }` | Prefix publik service Rust, dipisah dari `/api/*` dan frontend |

## Catatan dan limitasi runtime Rust (Beta)

- Runtime Rust di Vercel masih **Beta** dan berjalan di Fluid compute.
- Batas durasi default 300 detik (Hobby) — atur `functions.maxDuration` di `vercel.json` bila perlu.
- Body request maksimal 4.5 MB.
- Filesystem read-only, hanya `/tmp` (maks 500 MB) dan bersifat sementara.
- Jangan mengandalkan `tokio::spawn` untuk pekerjaan yang harus selesai setelah response;
  selesaikan pekerjaan sebelum mengembalikan response, atau pakai Cron/Workflow.
- Prebuilt deployment dari Windows tidak didukung — pakai `vercel deploy --prod`
  (build di Vercel), bukan `vercel build` + `--prebuilt`.
- Butuh dependency Linux kustom, image Docker yang sudah ada, atau server HTTP
  long-running? Deploy sebagai container:
  <https://vercel.com/kb/guide/deploy-rust-on-vercel-with-docker>

## Troubleshooting

| Gejala | Penyebab / solusi |
| --- | --- |
| Deployment Summary: `rust-backend` **0 function** | `entrypoint` belum diisi di `services["rust-backend"]`, sehingga service dibuild sebagai static. Isi `"entrypoint": "api/index.rs"`. |
| Build gagal / function 404 | Pastikan setiap file `api/*.rs` punya `[[bin]]` dengan `path` yang sama persis |
| Semua path `/rust-api/*` 404 | Cek `entrypoint` service dan `dest: "/index"` pada route di dalam service. Di dalam service function selalu bernama `index` (route `/`), bukan `api/index` |
| Deploy tunggal `rust-backend` jalan, tapi multi-service 404 | Wajar: deploy tunggal memakai function `api/index.rs` di `/api/index`, sedangkan di dalam service function-nya diganti jadi `index` di `/`. Pakai `routes` dengan `dest: "/index"` |
| Route Axum 404 padahal function jalan | Route didaftarkan di luar `API_PREFIX`; gunakan `Router::nest(API_PREFIX, ...)`. Jangan pakai rewrite di dalam service karena mengubah path yang dilihat kode |
| `cargo run` error "no bin target" | Memang disengaja; gunakan `cargo run --example dev-server` |
| Error compile edition 2024 | `rustup update stable` (toolchain lokal harus terbaru) |

## Referensi

- Runtime Rust: <https://vercel.com/docs/functions/runtimes/rust>
- Panduan function Rust + Axum: <https://vercel.com/kb/guide/vercel-functions-on-rust>

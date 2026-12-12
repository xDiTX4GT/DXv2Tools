# DXv2Tools Backend (Rust)

Rewrite backend DXv2Tools dengan Rust + [Axum](https://github.com/tokio-rs/axum), di-deploy sebagai
[Vercel Functions](https://vercel.com/docs/functions) memakai runtime Rust native (`vercel_runtime` 2.x).

## Struktur project

```
api/index.rs           # Entry point Vercel Function (adapter VercelLayer)
examples/dev-server.rs # HTTP server biasa untuk development lokal
src/lib.rs             # Router Axum bersama (satu-satunya tempat menambah route)
Cargo.toml             # Dependency + [[bin]] "api"
```

Service ini didaftarkan sebagai `rust-backend` di `vercel.json` root project dan
diekspos di prefix `/rust-api`:

```
/rust-api, /rust-api/*  -> service "rust-backend" (rewrite internal /(.*) -> /api/index)
/api/*                  -> service "backend" (FastAPI)
/*                      -> service "frontend" (Vite SPA)
```

Prefix `/rust-api` dipakai agar tidak bertabrakan dengan catch-all frontend maupun
route `/api/*` FastAPI. Request di dalam service di-rewrite ke function `/api/index`,
lalu Axum mencocokkan route berdasarkan path asli (`/rust-api/...`).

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
   Vercel membaca `services` di `vercel.json` root dan mendeteksi Rust dari
   `rust-backend/api/*.rs` + `Cargo.toml`.

`target/` tidak perlu di-commit (sudah ada di `.gitignore`), Vercel yang melakukan build.

## Menambah endpoint

Cukup tambahkan route di `src/lib.rs` di dalam router yang sudah di-`nest` pada
`API_PREFIX`:

```rust
pub fn app() -> Router {
    Router::new().nest(
        API_PREFIX,
        Router::new()
            .route("/", get(hello))
            .route("/health", get(health)),
    )
}
```

Route baru otomatis tersedia di `/rust-api/...` tanpa mengubah `vercel.json`. Jangan
mendaftarkan route di luar `API_PREFIX`, karena path tersebut sudah dimiliki frontend
(catch-all) atau FastAPI (`/api/*`).

Kalau butuh function terpisah (mis. `/rust-api/public`), buat file baru di `api/`,
tambahkan `[[bin]]` dengan path yang sesuai di `Cargo.toml`, lalu sesuaikan rewrite
internal service `rust-backend` di `vercel.json`.
Hobby dibatasi 12 function per deployment, jadi untuk backend biasa
satu router + catch-all lebih efisien.

## Konfigurasi penting

| File | Isi | Keterangan |
| --- | --- | --- |
| `Cargo.toml` | `[[bin]] api = api/index.rs` | Setiap handler di `api/` wajib punya `[[bin]]` unik |
| `Cargo.toml` | `vercel_runtime = { version = "2.4", features = ["axum"] }` | Menyediakan `VercelLayer` untuk Axum |
| `vercel.json` (root) | `services["rust-backend"].root = "rust-backend"` | Mendaftarkan service Rust di deployment yang sama |
| `vercel.json` (root) | `services["rust-backend"].rewrites /(.*) -> /api/index` | Semua request di dalam service masuk ke satu function |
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
| Build gagal / function 404 | Pastikan setiap file `api/*.rs` punya `[[bin]]` dengan `path` yang sama persis |
| Semua path `/rust-api/*` 404 | Cek rewrite internal service `rust-backend` mengarah ke `/api/index` |
| Route Axum 404 padahal function jalan | Route didaftarkan di luar `API_PREFIX`; gunakan `Router::nest(API_PREFIX, ...)` |
| `cargo run` error "no bin target" | Memang disengaja; gunakan `cargo run --example dev-server` |
| Error compile edition 2024 | `rustup update stable` (toolchain lokal harus terbaru) |

## Referensi

- Runtime Rust: <https://vercel.com/docs/functions/runtimes/rust>
- Panduan function Rust + Axum: <https://vercel.com/kb/guide/vercel-functions-on-rust>

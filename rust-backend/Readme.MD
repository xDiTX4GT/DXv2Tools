# DXv2Tools Backend (Rust)

Rewrite backend DXv2Tools dengan Rust + [Axum](https://github.com/tokio-rs/axum), di-deploy sebagai
[Vercel Functions](https://vercel.com/docs/functions) memakai runtime Rust native (`vercel_runtime` 2.x).

## Struktur project

```
api/index.rs          # Entry point Vercel Function (adapter VercelLayer)
examples/dev-server.rs# HTTP server biasa untuk development lokal
src/lib.rs            # Router Axum bersama (satu-satunya tempat menambah route)
vercel.json           # Rewrite catch-all -> /api/index + region
.vercelignore         # File yang tidak perlu di-upload ke Vercel
Cargo.toml            # Dependency + [[bin]] "api"
```

Semua request (`/`, `/apa-saja`) di-rewrite ke function `/api/index`, lalu Axum yang
mencocokkan route-nya berdasarkan path asli.

## Development lokal

### Sebagai server biasa (paling cepat)

```bash
cargo run --example dev-server          # http://localhost:3000
PORT=8080 cargo run --example dev-server
```

### Sebagai Vercel Function (mirip production)

```bash
npx vercel dev                          # butuh `vercel login` sekali
```

`vercel dev` meng-compile `api/index.rs` dan menyajikannya lewat bridge runtime Vercel.

## Deploy ke Vercel

Prasyarat: Node.js + Vercel CLI, Rust stable (project ini memakai edition 2024).

### Via CLI

```bash
npx vercel login
npx vercel deploy --prod
```

### Via Git

1. Push repo ini ke GitHub/GitLab/Bitbucket.
2. Import project di dashboard Vercel.
3. Tidak perlu mengisi Framework Preset, Build Command, atau Output Directory —
   Vercel mendeteksi `api/*.rs` dan mem-build dari source memakai `Cargo.toml`.

`target/` tidak perlu di-commit (sudah ada di `.gitignore`), Vercel yang melakukan build.

## Menambah endpoint

Cukup tambahkan route di `src/lib.rs`:

```rust
pub fn app() -> Router {
    Router::new()
        .route("/", get(hello))
        .route("/health", get(health))
}
```

Karena `vercel.json` me-rewrite semua path ke `/api/index`, route baru langsung bisa
diakses tanpa mengubah konfigurasi apa pun.

Kalau butuh function terpisah (mis. `/api/public`), buat file baru di `api/`, tambahkan
`[[bin]]` dengan path yang sesuai di `Cargo.toml`, lalu sesuaikan `vercel.json`.
Hobby dibatasi 12 function per deployment, jadi untuk backend biasa
satu router + catch-all lebih efisien.

## Konfigurasi penting

| File | Isi | Keterangan |
| --- | --- | --- |
| `Cargo.toml` | `[[bin]] api = api/index.rs` | Setiap handler di `api/` wajib punya `[[bin]]` unik |
| `Cargo.toml` | `vercel_runtime = { version = "2.4", features = ["axum"] }` | Menyediakan `VercelLayer` untuk Axum |
| `vercel.json` | `rewrites /(.*) -> /api/index` | Semua path masuk ke satu function |
| `vercel.json` | `regions: ["sin1"]` | Singapore (terdekat dengan Indonesia); ganti sesuai kebutuhan |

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
| Semua path 404 | Cek `rewrites` di `vercel.json` mengarah ke `/api/index` |
| `cargo run` error "no bin target" | Memang disengaja; gunakan `cargo run --example dev-server` |
| Error compile edition 2024 | `rustup update stable` (toolchain lokal harus terbaru) |

## Referensi

- Runtime Rust: <https://vercel.com/docs/functions/runtimes/rust>
- Panduan function Rust + Axum: <https://vercel.com/kb/guide/vercel-functions-on-rust>

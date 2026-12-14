-- Baseline schema untuk database yang sebelumnya dikelola SQLAlchemy.
--
-- JANGAN dijalankan otomatis oleh aplikasi. Jalankan manual/CI satu kali
-- terhadap database yang sudah ada (idempotent), setelah backup.
--
-- Catatan:
-- - Backend Rust selalu mengisi timestamp secara eksplisit karena DDL lama
--   tidak punya server-side default.
-- - `in_guild` diberi DEFAULT FALSE agar cocok dengan ensure_user_columns().
-- - Nama index mengikuti konvensi SQLAlchemy (ix_<table>_<column>).
-- - Verifikasi schema production tetap diperlukan (UNRESOLVED-01).

CREATE TABLE IF NOT EXISTS app_settings (
    key        VARCHAR(100) NOT NULL,
    value      TEXT         NOT NULL,
    updated_at TIMESTAMPTZ  NOT NULL,
    PRIMARY KEY (key)
);

CREATE INDEX IF NOT EXISTS ix_app_settings_key ON app_settings (key);

CREATE TABLE IF NOT EXISTS users (
    id            SERIAL       NOT NULL,
    discord_id    VARCHAR(32)  NOT NULL,
    username      VARCHAR(100) NOT NULL,
    global_name   VARCHAR(100),
    email         VARCHAR(255),
    avatar        VARCHAR(255),
    roles         TEXT,
    in_guild      BOOLEAN      NOT NULL DEFAULT FALSE,
    created_at    TIMESTAMPTZ  NOT NULL,
    last_login_at TIMESTAMPTZ  NOT NULL,
    PRIMARY KEY (id)
);

-- Kolom legacy yang ditambahkan backend Python lewat ensure_user_columns().
ALTER TABLE users ADD COLUMN IF NOT EXISTS roles TEXT;
ALTER TABLE users ADD COLUMN IF NOT EXISTS in_guild BOOLEAN NOT NULL DEFAULT FALSE;

CREATE UNIQUE INDEX IF NOT EXISTS ix_users_discord_id ON users (discord_id);
CREATE INDEX IF NOT EXISTS ix_users_id ON users (id);

CREATE TABLE IF NOT EXISTS user_sessions (
    token      VARCHAR(128) NOT NULL,
    user_id    INTEGER      NOT NULL,
    created_at TIMESTAMPTZ  NOT NULL,
    expires_at TIMESTAMPTZ  NOT NULL,
    PRIMARY KEY (token),
    CONSTRAINT user_sessions_user_id_fkey
        FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS ix_user_sessions_token ON user_sessions (token);
CREATE INDEX IF NOT EXISTS ix_user_sessions_user_id ON user_sessions (user_id);

CREATE TABLE IF NOT EXISTS download_records (
    id         SERIAL      NOT NULL,
    user_id    INTEGER     NOT NULL,
    app_id     INTEGER     NOT NULL,
    source     VARCHAR(32) NOT NULL,
    created_at TIMESTAMPTZ NOT NULL,
    PRIMARY KEY (id),
    CONSTRAINT download_records_user_id_fkey
        FOREIGN KEY (user_id) REFERENCES users (id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS ix_download_records_user_id ON download_records (user_id);
CREATE INDEX IF NOT EXISTS ix_download_records_created_at ON download_records (created_at);
CREATE INDEX IF NOT EXISTS ix_download_records_id ON download_records (id);

CREATE TABLE IF NOT EXISTS oauth_states (
    state      VARCHAR(128) NOT NULL,
    created_at TIMESTAMPTZ  NOT NULL,
    expires_at TIMESTAMPTZ  NOT NULL,
    PRIMARY KEY (state)
);

CREATE INDEX IF NOT EXISTS ix_oauth_states_state ON oauth_states (state);

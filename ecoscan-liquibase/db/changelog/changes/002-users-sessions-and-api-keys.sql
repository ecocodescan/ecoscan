--liquibase formatted sql

--changeset ecoscan:002-users-sessions-and-api-keys labels:schema,auth,security
--comment: Enterprise users (100k+ banking scale), DB-backed persistent refresh sessions, and scoped SHA-256 CI API keys
CREATE TABLE IF NOT EXISTS users (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id              BIGINT NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    email               TEXT NOT NULL,
    email_lower         TEXT GENERATED ALWAYS AS (lower(email)) STORED,
    full_name           TEXT NOT NULL,
    initials            TEXT NOT NULL,
    role                TEXT NOT NULL DEFAULT 'Developer',
    rbac_role           TEXT NOT NULL DEFAULT 'developer',
    password_hash       TEXT NOT NULL,
    gcp_iap_subject     TEXT,
    is_active           BOOLEAN NOT NULL DEFAULT TRUE,
    last_login_at       TIMESTAMPTZ,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at          TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CONSTRAINT uq_users_email_lower UNIQUE (email_lower)
);

CREATE INDEX IF NOT EXISTS idx_users_org_role ON users (org_id, rbac_role);
CREATE INDEX IF NOT EXISTS idx_users_iap_subject ON users (gcp_iap_subject) WHERE gcp_iap_subject IS NOT NULL;

CREATE TABLE IF NOT EXISTS user_sessions (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    user_id             UUID NOT NULL REFERENCES users(id) ON DELETE CASCADE,
    org_id              BIGINT NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    family_id           UUID NOT NULL,
    refresh_token_hash  TEXT NOT NULL UNIQUE,
    user_agent          TEXT NOT NULL DEFAULT '',
    ip_address          TEXT NOT NULL DEFAULT '',
    expires_at          TIMESTAMPTZ NOT NULL,
    revoked_at          TIMESTAMPTZ,
    last_seen_at        TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_user_sessions_active
    ON user_sessions (user_id, revoked_at, expires_at DESC);
CREATE INDEX IF NOT EXISTS idx_user_sessions_family
    ON user_sessions (family_id);

CREATE TABLE IF NOT EXISTS api_keys (
    id                  UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    org_id              BIGINT NOT NULL REFERENCES organizations(id) ON DELETE CASCADE,
    created_by_user_id  UUID REFERENCES users(id) ON DELETE SET NULL,
    name                TEXT NOT NULL,
    key_prefix          TEXT NOT NULL,
    key_sha256          TEXT NOT NULL UNIQUE,
    scopes              TEXT[] NOT NULL DEFAULT ARRAY['scans:write', 'telemetry:read'],
    is_active           BOOLEAN NOT NULL DEFAULT TRUE,
    last_used_at        TIMESTAMPTZ,
    expires_at          TIMESTAMPTZ,
    created_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE INDEX IF NOT EXISTS idx_api_keys_org_active ON api_keys (org_id, is_active);
--rollback DROP TABLE IF EXISTS api_keys; DROP TABLE IF EXISTS user_sessions; DROP TABLE IF EXISTS users;

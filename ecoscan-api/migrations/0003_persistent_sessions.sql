-- Persistent DB-backed user refresh sessions & scoped API key audit columns
-- (Mirrored in ecoscan-liquibase/db/changelog/changes/002-users-sessions-and-api-keys.sql)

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

ALTER TABLE api_keys ADD COLUMN IF NOT EXISTS created_by_user_id UUID REFERENCES users(id) ON DELETE SET NULL;
ALTER TABLE api_keys ADD COLUMN IF NOT EXISTS last_used_at TIMESTAMPTZ;

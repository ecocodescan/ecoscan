-- Optional Neon-only check feed. Never put customer data in this shared table.
CREATE TABLE IF NOT EXISTS public.ecoscan_realtime_checks (
    id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    created_at timestamptz NOT NULL DEFAULT now()
);

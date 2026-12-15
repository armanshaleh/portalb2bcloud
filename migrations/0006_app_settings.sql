-- Company settings edited by a superuser in the portal (letterhead, payment accounts, payment terms).
-- Environment variables only provide the initial values until the first save.
CREATE TABLE app_settings (
    key        text PRIMARY KEY,
    value      jsonb NOT NULL,
    updated_at timestamptz NOT NULL DEFAULT now(),
    updated_by uuid REFERENCES users(id) ON DELETE SET NULL
);

-- Ticket priority (shown in Ticket Info, set by the customer when opening and changed by staff)
-- and an optional attachment on each reply ("Lampirkan" in the reply box).
ALTER TABLE tickets ADD COLUMN IF NOT EXISTS priority text NOT NULL DEFAULT 'NORMAL';
DO $$ BEGIN
  ALTER TABLE tickets ADD CONSTRAINT tickets_priority_chk CHECK (priority IN ('LOW', 'NORMAL', 'HIGH', 'URGENT'));
EXCEPTION WHEN duplicate_object THEN NULL; END $$;
ALTER TABLE ticket_messages ADD COLUMN IF NOT EXISTS attachment_path text;
ALTER TABLE ticket_messages ADD COLUMN IF NOT EXISTS attachment_mime text;
ALTER TABLE ticket_messages ADD COLUMN IF NOT EXISTS attachment_name text;

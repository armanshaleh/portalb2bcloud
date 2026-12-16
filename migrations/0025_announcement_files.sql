-- Attachments on announcements (PDF or PNG, up to 5 each).
CREATE TABLE IF NOT EXISTS announcement_files (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  announcement_id uuid NOT NULL REFERENCES announcements(id) ON DELETE CASCADE,
  file_path text NOT NULL,
  mime_type text NOT NULL,
  original_name text NOT NULL,
  file_size bigint NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS announcement_files_idx ON announcement_files(announcement_id, created_at);

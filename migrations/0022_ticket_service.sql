-- A ticket may point at one of the customer's services (optional).
ALTER TABLE tickets ADD COLUMN IF NOT EXISTS service_id uuid REFERENCES user_services(id) ON DELETE SET NULL;
CREATE INDEX IF NOT EXISTS tickets_service_idx ON tickets(service_id, created_at DESC) WHERE service_id IS NOT NULL;

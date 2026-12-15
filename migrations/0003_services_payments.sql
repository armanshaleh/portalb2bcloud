-- Service management & inventory, payment-proof review.

-- ───────────── Services: inventory fields + automatic SVC-26-00001 codes ─────────────
ALTER TABLE user_services
  ADD COLUMN rack text,
  ADD COLUMN u_position text,
  ADD COLUMN ip_addresses text,
  ADD COLUMN vlan text,
  ADD COLUMN notes text,
  ADD COLUMN updated_at timestamptz NOT NULL DEFAULT now();
CREATE INDEX user_services_status_idx ON user_services(status);

CREATE TABLE service_counters (yr smallint PRIMARY KEY, last_seq integer NOT NULL DEFAULT 0);

CREATE OR REPLACE FUNCTION assign_service_code() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE y smallint := (extract(year FROM now())::int % 100)::smallint; seq integer;
BEGIN
  IF NEW.service_code IS NULL OR NEW.service_code = 'AUTO' THEN
    INSERT INTO service_counters(yr, last_seq) VALUES (y, 1)
    ON CONFLICT (yr) DO UPDATE SET last_seq = service_counters.last_seq + 1 RETURNING last_seq INTO seq;
    NEW.service_code := 'SVC-' || lpad(y::text, 2, '0') || '-' || lpad(seq::text, 5, '0');
  END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER user_services_code BEFORE INSERT ON user_services FOR EACH ROW EXECUTE FUNCTION assign_service_code();
CREATE TRIGGER user_services_touch BEFORE UPDATE ON user_services FOR EACH ROW EXECUTE FUNCTION touch_updated_at();

-- Customers hear about every service status change (activation, suspension, termination).
CREATE OR REPLACE FUNCTION notify_service_status() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF TG_OP = 'INSERT' OR NEW.status IS DISTINCT FROM OLD.status THEN
    INSERT INTO notifications(user_id, title, body, link)
    SELECT c.user_id,
      CASE NEW.status WHEN 'ACTIVE' THEN 'Service activated' WHEN 'SUSPENDED' THEN 'Service suspended'
                      WHEN 'TERMINATED' THEN 'Service terminated' ELSE 'New service registered' END,
      NEW.service_code || ' · ' || NEW.service_name || ' is now ' || replace(NEW.status::text, '_', ' ') || '.',
      '/user/dashboard'
    FROM customers c WHERE c.id = NEW.customer_id AND c.archived_at IS NULL;
  END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER user_services_notify AFTER INSERT OR UPDATE OF status ON user_services FOR EACH ROW EXECUTE FUNCTION notify_service_status();

-- ───────────── Payment proofs: staff review ─────────────
ALTER TABLE billing_attachments
  ADD COLUMN review_note text,
  ADD COLUMN reviewed_by uuid REFERENCES users(id),
  ADD COLUMN reviewed_at timestamptz;
CREATE INDEX billing_attachments_pending_idx ON billing_attachments(document_id) WHERE status = 'PENDING';

CREATE OR REPLACE FUNCTION notify_attachment_review() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.status IS DISTINCT FROM OLD.status AND NEW.status IN ('VERIFIED','REJECTED') THEN
    INSERT INTO notifications(user_id, title, body, link)
    SELECT c.user_id,
      CASE WHEN NEW.status = 'VERIFIED' THEN 'Payment document accepted' ELSE 'Payment document rejected' END,
      d.doc_number || ' · ' || NEW.original_name || CASE WHEN NEW.review_note IS NOT NULL THEN ' — ' || NEW.review_note ELSE '' END,
      '/user/billing/' || d.id
    FROM billing_documents d JOIN customers c ON c.id = d.customer_id WHERE d.id = NEW.document_id;
  END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER billing_attachments_notify AFTER UPDATE OF status ON billing_attachments FOR EACH ROW EXECUTE FUNCTION notify_attachment_review();

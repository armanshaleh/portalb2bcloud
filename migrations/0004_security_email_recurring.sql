-- 2FA, persistent rate limiting, single-use captcha, email outbox, KYC per-document review,
-- recurring invoices, language preference.

-- ───────────── Users: 2FA, email & language preferences ─────────────
ALTER TABLE users
  ADD COLUMN totp_secret text,
  ADD COLUMN totp_enabled_at timestamptz,
  ADD COLUMN totp_last_step bigint,
  ADD COLUMN email_notifications boolean NOT NULL DEFAULT true,
  ADD COLUMN language text NOT NULL DEFAULT 'id' CHECK (language IN ('id','en'));

CREATE TABLE user_recovery_codes (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  code_hash text NOT NULL,
  used_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX user_recovery_codes_user_idx ON user_recovery_codes(user_id);

-- ───────────── Persistent fixed-window rate limiter & single-use captcha ─────────────
CREATE TABLE rate_limits (
  key text PRIMARY KEY,
  hits integer NOT NULL,
  window_start timestamptz NOT NULL
);
CREATE TABLE captcha_nonces (
  nonce text PRIMARY KEY,
  expires_at timestamptz NOT NULL
);

-- ───────────── Email outbox: every notification can also be emailed ─────────────
ALTER TABLE notifications
  ADD COLUMN emailed_at timestamptz,
  ADD COLUMN email_attempts smallint NOT NULL DEFAULT 0;
CREATE INDEX notifications_email_pending_idx ON notifications(created_at) WHERE emailed_at IS NULL;
-- Existing notifications are history; never email them retroactively.
UPDATE notifications SET emailed_at = created_at WHERE emailed_at IS NULL;

-- E-Pass code travels in the ticket notification so the emailed copy is usable at DC security.
CREATE OR REPLACE FUNCTION notify_ticket_update() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.status IS DISTINCT FROM OLD.status THEN
    INSERT INTO notifications(user_id, title, body, link)
    SELECT c.user_id, 'Ticket ' || NEW.ticket_no || ' · ' || NEW.status::text,
           NEW.subject || CASE WHEN NEW.status = 'APPROVED' AND NEW.epass_code IS NOT NULL THEN ' — E-Pass: ' || NEW.epass_code ELSE '' END,
           '/user/tickets/' || NEW.id
    FROM customers c WHERE c.id = NEW.customer_id;
  END IF;
  RETURN NEW;
END $$;

-- ───────────── KYC: per-document review & re-upload ─────────────
ALTER TABLE legal_documents ADD COLUMN review_note text;

CREATE OR REPLACE FUNCTION notify_document_review() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.status IS DISTINCT FROM OLD.status AND NEW.status = 'REJECTED' THEN
    INSERT INTO notifications(user_id, title, body, link)
    SELECT c.user_id, 'Document needs a new upload', replace(NEW.doc_type::text, '_', ' ') || COALESCE(' — ' || NEW.review_note, ''), '/user/dashboard'
    FROM customers c WHERE c.id = NEW.customer_id;
  END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER legal_documents_notify AFTER UPDATE OF status ON legal_documents FOR EACH ROW EXECUTE FUNCTION notify_document_review();

-- ───────────── Recurring invoices ─────────────
ALTER TABLE user_services
  ADD COLUMN next_invoice_date date,
  ADD COLUMN setup_billed boolean NOT NULL DEFAULT false;
-- Services that were already active keep being billed from the next 1st of the month.
UPDATE user_services SET next_invoice_date = (date_trunc('month', now()) + interval '1 month')::date, setup_billed = true WHERE status = 'ACTIVE';
CREATE INDEX user_services_next_invoice_idx ON user_services(next_invoice_date) WHERE status = 'ACTIVE';

ALTER TABLE billing_items ADD COLUMN service_id uuid REFERENCES user_services(id) ON DELETE SET NULL;
ALTER TABLE billing_documents ADD COLUMN is_recurring boolean NOT NULL DEFAULT false;

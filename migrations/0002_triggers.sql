-- Database-level invariants: numbering, guards and notifications.
-- These hold for every writer (app, psql, future tools), exactly as in the original design.

CREATE OR REPLACE FUNCTION account_enabled(_user_id uuid) RETURNS boolean
LANGUAGE sql STABLE AS $$
  SELECT EXISTS (SELECT 1 FROM users u WHERE u.id = _user_id AND u.disabled_at IS NULL)
     AND NOT EXISTS (SELECT 1 FROM customers c WHERE c.user_id = _user_id AND c.archived_at IS NOT NULL)
$$;

CREATE OR REPLACE FUNCTION touch_updated_at() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN NEW.updated_at := now(); RETURN NEW; END $$;

-- ENT-26-00001 / IND-26-00001 per type per year
CREATE OR REPLACE FUNCTION assign_customer_code() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE yr smallint; seq integer;
BEGIN
  yr := (extract(year FROM now())::int % 100)::smallint;
  INSERT INTO customer_code_counters (code_year, code_type, last_seq) VALUES (yr, NEW.customer_type, 1)
  ON CONFLICT (code_year, code_type) DO UPDATE SET last_seq = customer_code_counters.last_seq + 1
  RETURNING last_seq INTO seq;
  NEW.customer_code := NEW.customer_type::text || '-' || lpad(yr::text, 2, '0') || '-' || lpad(seq::text, 5, '0');
  RETURN NEW;
END $$;
CREATE TRIGGER trg_assign_customer_code BEFORE INSERT ON customers FOR EACH ROW EXECUTE FUNCTION assign_customer_code();
CREATE TRIGGER trg_customers_touch BEFORE UPDATE ON customers FOR EACH ROW EXECUTE FUNCTION touch_updated_at();

-- INV-ENT/ATT/2026/XII/0001
CREATE OR REPLACE FUNCTION assign_billing_number() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE ctype customer_type; y smallint; m smallint; seq integer;
  romans text[] := ARRAY['I','II','III','IV','V','VI','VII','VIII','IX','X','XI','XII'];
BEGIN
  SELECT customer_type INTO ctype FROM customers WHERE id = NEW.customer_id;
  y := extract(year FROM NEW.issue_date); m := extract(month FROM NEW.issue_date);
  INSERT INTO billing_doc_counters(doc_type, customer_type, doc_year, doc_month, last_seq) VALUES (NEW.doc_type, ctype, y, m, 1)
  ON CONFLICT (doc_type, customer_type, doc_year, doc_month) DO UPDATE SET last_seq = billing_doc_counters.last_seq + 1
  RETURNING last_seq INTO seq;
  NEW.doc_number := NEW.doc_type::text || '-' || ctype::text || '/ATT/' || y || '/' || romans[m] || '/' || lpad(seq::text, 4, '0');
  RETURN NEW;
END $$;
CREATE TRIGGER billing_documents_number BEFORE INSERT ON billing_documents FOR EACH ROW EXECUTE FUNCTION assign_billing_number();

-- TCK-2026-00001
CREATE OR REPLACE FUNCTION assign_ticket_no() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE y smallint := extract(year FROM now()); seq integer;
BEGIN
  INSERT INTO ticket_counters(yr, last_seq) VALUES (y, 1)
  ON CONFLICT (yr) DO UPDATE SET last_seq = ticket_counters.last_seq + 1 RETURNING last_seq INTO seq;
  NEW.ticket_no := 'TCK-' || y || '-' || lpad(seq::text, 5, '0');
  RETURN NEW;
END $$;
CREATE TRIGGER tickets_number BEFORE INSERT ON tickets FOR EACH ROW EXECUTE FUNCTION assign_ticket_no();
CREATE TRIGGER tickets_touch BEFORE UPDATE ON tickets FOR EACH ROW EXECUTE FUNCTION touch_updated_at();

-- E-Pass only lives while a ticket is APPROVED
CREATE OR REPLACE FUNCTION revoke_inactive_epass() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN IF NEW.status <> 'APPROVED' THEN NEW.epass_code := NULL; END IF; RETURN NEW; END $$;
CREATE TRIGGER revoke_ticket_epass BEFORE INSERT OR UPDATE ON tickets FOR EACH ROW EXECUTE FUNCTION revoke_inactive_epass();

-- Archived / unverified customers cannot order or open operational tickets; DC tickets need full details
CREATE OR REPLACE FUNCTION guard_customer_operations() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE c customers;
BEGIN
  SELECT * INTO c FROM customers WHERE id = NEW.customer_id;
  IF c.archived_at IS NOT NULL THEN RAISE EXCEPTION 'Archived accounts cannot create requests' USING ERRCODE = 'P0001'; END IF;
  IF TG_TABLE_NAME = 'pre_orders' AND c.status <> 'VERIFIED' THEN
    RAISE EXCEPTION 'Verification is required before ordering' USING ERRCODE = 'P0001';
  END IF;
  IF TG_TABLE_NAME = 'tickets' THEN
    IF c.status <> 'VERIFIED' AND NEW.category NOT IN ('GENERAL','BILLING','REACTIVATION') THEN
      RAISE EXCEPTION 'Verification is required for operational tickets' USING ERRCODE = 'P0001';
    END IF;
    IF NEW.category = 'VISIT_DC' AND (coalesce(trim(NEW.details->>'visitors'),'') = '' OR coalesce(trim(NEW.details->>'identity_numbers'),'') = '' OR coalesce(trim(NEW.details->>'schedule'),'') = '') THEN
      RAISE EXCEPTION 'Complete visitor identities and schedule are required' USING ERRCODE = 'P0001';
    END IF;
    IF NEW.category = 'GOODS_IN' AND (coalesce(trim(NEW.details->>'device_type'),'') = '' OR coalesce(trim(NEW.details->>'brand_model'),'') = '' OR coalesce(trim(NEW.details->>'serial_number'),'') = '' OR coalesce(trim(NEW.details->>'rack_u'),'') = '') THEN
      RAISE EXCEPTION 'Complete device and rack details are required' USING ERRCODE = 'P0001';
    END IF;
    IF NEW.category = 'GOODS_OUT' AND (coalesce(trim(NEW.details->>'withdrawal_details'),'') = '' OR coalesce(trim(NEW.details->>'serial_number'),'') = '' OR coalesce(trim(NEW.details->>'removal_date'),'') = '' OR NEW.attachment_path IS NULL) THEN
      RAISE EXCEPTION 'Withdrawal details, date and authorization letter are required' USING ERRCODE = 'P0001';
    END IF;
  END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER guard_preorder_creation BEFORE INSERT ON pre_orders FOR EACH ROW EXECUTE FUNCTION guard_customer_operations();
CREATE TRIGGER guard_ticket_creation BEFORE INSERT ON tickets FOR EACH ROW EXECUTE FUNCTION guard_customer_operations();

CREATE OR REPLACE FUNCTION guard_ticket_reply() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF EXISTS (SELECT 1 FROM tickets WHERE id = NEW.ticket_id AND status = 'CLOSED') THEN
    RAISE EXCEPTION 'Closed tickets do not accept replies' USING ERRCODE = 'P0001';
  END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER guard_ticket_message BEFORE INSERT ON ticket_messages FOR EACH ROW EXECUTE FUNCTION guard_ticket_reply();

-- ───────────── Notifications ─────────────
CREATE OR REPLACE FUNCTION notify_customer_status() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.status IS DISTINCT FROM OLD.status THEN
    INSERT INTO notifications(user_id, title, body, link) VALUES (
      NEW.user_id,
      CASE NEW.status WHEN 'VERIFIED' THEN 'Account verified' WHEN 'REJECTED' THEN 'Verification rejected' WHEN 'SUSPENDED' THEN 'Account suspended' ELSE 'Account status updated' END,
      CASE WHEN NEW.status = 'REJECTED' THEN COALESCE(NEW.rejection_reason, 'Please review your documents.') ELSE 'Your account status is now ' || NEW.status::text || '.' END,
      '/user/dashboard');
  END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER customers_notify_status AFTER UPDATE OF status ON customers FOR EACH ROW EXECUTE FUNCTION notify_customer_status();

CREATE OR REPLACE FUNCTION notify_monitor_assignment() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  INSERT INTO notifications(user_id, title, body, link)
  SELECT c.user_id, 'New network monitor available', 'You can now view "' || m.name || '".', '/user/network'
  FROM customers c, network_monitors m WHERE c.id = NEW.customer_id AND m.id = NEW.monitor_id;
  RETURN NEW;
END $$;
CREATE TRIGGER monitor_assignment_notify AFTER INSERT ON monitor_assignments FOR EACH ROW EXECUTE FUNCTION notify_monitor_assignment();

CREATE OR REPLACE FUNCTION notify_announcement() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.is_published AND (TG_OP = 'INSERT' OR NOT OLD.is_published) THEN
    INSERT INTO notifications(user_id, title, body, link)
    SELECT c.user_id, 'Announcement: ' || NEW.title, left(NEW.body, 160), '/user/announcements'
    FROM customers c WHERE c.status = 'VERIFIED' AND c.archived_at IS NULL;
  END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER announcement_notify AFTER INSERT OR UPDATE OF is_published ON announcements FOR EACH ROW EXECUTE FUNCTION notify_announcement();

-- Fix vs. original: re-approving a REJECTED document also notifies the customer.
CREATE OR REPLACE FUNCTION notify_billing_release() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.status IN ('APPROVED','SENT') AND OLD.status IN ('PENDING_APPROVAL','REJECTED') THEN
    INSERT INTO notifications(user_id, title, body, link)
    SELECT c.user_id, 'New document: ' || NEW.doc_number, 'Total ' || to_char(NEW.total, 'FM999G999G999G990') || ' IDR', '/user/billing'
    FROM customers c WHERE c.id = NEW.customer_id;
  END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER billing_documents_notify AFTER UPDATE OF status ON billing_documents FOR EACH ROW EXECUTE FUNCTION notify_billing_release();

CREATE OR REPLACE FUNCTION notify_ticket_update() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.status IS DISTINCT FROM OLD.status THEN
    INSERT INTO notifications(user_id, title, body, link)
    SELECT c.user_id, 'Ticket ' || NEW.ticket_no || ' · ' || NEW.status::text, NEW.subject, '/user/tickets/' || NEW.id
    FROM customers c WHERE c.id = NEW.customer_id;
  END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER tickets_notify AFTER UPDATE OF status ON tickets FOR EACH ROW EXECUTE FUNCTION notify_ticket_update();

-- New tickets also reach staff (the original only notified staff on replies).
CREATE OR REPLACE FUNCTION notify_ticket_created() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  INSERT INTO notifications(user_id, title, body, link)
  SELECT DISTINCT r.user_id, 'New ticket ' || NEW.ticket_no, NEW.subject, '/backend/tickets/' || NEW.id
  FROM user_roles r WHERE r.role IN ('superuser','admin','operator') AND account_enabled(r.user_id);
  RETURN NEW;
END $$;
CREATE TRIGGER tickets_notify_created AFTER INSERT ON tickets FOR EACH ROW EXECUTE FUNCTION notify_ticket_created();

CREATE OR REPLACE FUNCTION notify_ticket_message() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.is_staff THEN
    INSERT INTO notifications(user_id, title, body, link)
    SELECT c.user_id, 'Reply on ' || t.ticket_no, left(NEW.body, 160), '/user/tickets/' || t.id
    FROM tickets t JOIN customers c ON c.id = t.customer_id WHERE t.id = NEW.ticket_id;
  ELSE
    INSERT INTO notifications(user_id, title, body, link)
    SELECT DISTINCT r.user_id, 'Customer reply on ' || t.ticket_no, left(NEW.body, 160), '/backend/tickets/' || t.id
    FROM user_roles r CROSS JOIN tickets t
    WHERE r.role IN ('superuser','admin','operator') AND account_enabled(r.user_id) AND t.id = NEW.ticket_id;
  END IF;
  RETURN NEW;
END $$;
CREATE TRIGGER ticket_messages_notify AFTER INSERT ON ticket_messages FOR EACH ROW EXECUTE FUNCTION notify_ticket_message();

CREATE OR REPLACE FUNCTION notify_contract_added() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  INSERT INTO notifications(user_id, title, body, link)
  SELECT c.user_id, 'New contract available', NEW.title, '/user/contracts' FROM customers c WHERE c.id = NEW.customer_id;
  RETURN NEW;
END $$;
CREATE TRIGGER contracts_notify AFTER INSERT ON contracts FOR EACH ROW EXECUTE FUNCTION notify_contract_added();

-- New pre-orders reach superusers who must approve them.
CREATE OR REPLACE FUNCTION notify_preorder_created() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  INSERT INTO notifications(user_id, title, body, link)
  SELECT DISTINCT r.user_id, 'New pre-order', 'A customer submitted a pre-order awaiting approval.', '/backend/orders'
  FROM user_roles r WHERE r.role = 'superuser' AND account_enabled(r.user_id);
  RETURN NEW;
END $$;
CREATE TRIGGER pre_orders_notify_created AFTER INSERT ON pre_orders FOR EACH ROW EXECUTE FUNCTION notify_preorder_created();

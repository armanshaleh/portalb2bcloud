-- Stage 4a — map the old roles to the company roles. 'admin' changes meaning: the old admin becomes CTO,
-- and 'admin' is now the Admin role (admin, legal, finance).
--   superuser → direktur · admin → cto · operator → manager
UPDATE user_roles SET role = 'cto' WHERE role = 'admin';
UPDATE user_roles SET role = 'direktur' WHERE role = 'superuser';
UPDATE user_roles SET role = 'manager' WHERE role = 'operator';

-- Ticket notifications reach NOC (Direktur, CTO, Manager).
CREATE OR REPLACE FUNCTION notify_ticket_created() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  INSERT INTO notifications(user_id, title, body, link)
  SELECT DISTINCT r.user_id, 'New ticket ' || NEW.ticket_no, NEW.subject, '/backend/tickets/' || NEW.id
  FROM user_roles r WHERE r.role IN ('direktur','cto','manager') AND account_enabled(r.user_id);
  RETURN NEW;
END $$;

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
    WHERE r.role IN ('direktur','cto','manager') AND account_enabled(r.user_id) AND t.id = NEW.ticket_id;
  END IF;
  RETURN NEW;
END $$;

-- New pre-orders reach sales approvers (Direktur, CTO).
CREATE OR REPLACE FUNCTION notify_preorder_created() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  INSERT INTO notifications(user_id, title, body, link)
  SELECT DISTINCT r.user_id, 'New pre-order', 'A customer submitted a pre-order awaiting approval.', '/backend/orders'
  FROM user_roles r WHERE r.role IN ('direktur','cto') AND account_enabled(r.user_id);
  RETURN NEW;
END $$;

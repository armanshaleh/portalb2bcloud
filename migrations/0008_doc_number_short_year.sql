-- Document numbers use a two-digit year: INV-ENT/ATT/26/XII/0001 (sequence still per type, customer type, month).
CREATE OR REPLACE FUNCTION assign_billing_number() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE ctype customer_type; y smallint; m smallint; seq integer;
  romans text[] := ARRAY['I','II','III','IV','V','VI','VII','VIII','IX','X','XI','XII'];
BEGIN
  SELECT customer_type INTO ctype FROM customers WHERE id = NEW.customer_id;
  y := extract(year FROM NEW.issue_date); m := extract(month FROM NEW.issue_date);
  INSERT INTO billing_doc_counters(doc_type, customer_type, doc_year, doc_month, last_seq) VALUES (NEW.doc_type, ctype, y, m, 1)
  ON CONFLICT (doc_type, customer_type, doc_year, doc_month) DO UPDATE SET last_seq = billing_doc_counters.last_seq + 1
  RETURNING last_seq INTO seq;
  NEW.doc_number := NEW.doc_type::text || '-' || ctype::text || '/ATT/' || lpad((y % 100)::text, 2, '0') || '/' || romans[m] || '/' || lpad(seq::text, 4, '0');
  RETURN NEW;
END $$;

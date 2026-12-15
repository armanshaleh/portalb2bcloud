-- Stage 2: Wise Zone service lines (Wise Cloud / Wise Network / Wise Managed), line kinds,
-- per-customer invoice merging, and the new customer code format (ENT-0001 / IND-0001).

CREATE TYPE service_line AS ENUM ('CLOUD', 'NETWORK', 'MANAGED');
CREATE TYPE line_kind AS ENUM ('MRC', 'OTC', 'JASA', 'PERANGKAT', 'OTHER');

ALTER TABLE products ADD COLUMN service_line service_line NOT NULL DEFAULT 'CLOUD';
UPDATE products SET service_line = CASE category
  WHEN 'DEDICATED_INTERNET' THEN 'NETWORK'::service_line
  WHEN 'OTHER' THEN 'MANAGED'::service_line
  ELSE 'CLOUD'::service_line END;

ALTER TABLE user_services ADD COLUMN service_line service_line NOT NULL DEFAULT 'CLOUD';
UPDATE user_services s SET service_line = p.service_line FROM products p WHERE p.id = s.product_id;

-- NULL = merged / general document (shown with the company logo).
ALTER TABLE billing_documents ADD COLUMN service_line service_line;
UPDATE billing_documents d SET service_line = sub.service_line
FROM (
  SELECT i.document_id, min(s.service_line::text)::service_line AS service_line, count(DISTINCT s.service_line) AS n
  FROM billing_items i JOIN user_services s ON s.id = i.service_id GROUP BY i.document_id
) sub
WHERE sub.document_id = d.id AND sub.n = 1;

ALTER TABLE billing_items ADD COLUMN line_kind line_kind NOT NULL DEFAULT 'OTHER';
UPDATE billing_items SET line_kind = 'MRC' WHERE service_id IS NOT NULL AND description NOT ILIKE '%setup fee%';
UPDATE billing_items SET line_kind = 'OTC' WHERE service_id IS NOT NULL AND description ILIKE '%setup fee%';

ALTER TABLE customers ADD COLUMN merge_invoices boolean NOT NULL DEFAULT false;

-- Stamp duty is no longer added to invoice totals: a physical stamp goes on paid receipts instead.
UPDATE billing_documents SET total = total - stamp_duty, stamp_duty = 0
WHERE stamp_duty > 0 AND status IN ('PENDING_APPROVAL', 'REJECTED');

-- Customer codes: ENT-0001 / IND-0001, one running sequence per type (existing codes are kept).
CREATE TABLE customer_code_seq (
  code_type customer_type PRIMARY KEY,
  last_seq integer NOT NULL
);
INSERT INTO customer_code_seq (code_type, last_seq)
SELECT t, (SELECT count(*) FROM customers c WHERE c.customer_type = t)
FROM unnest(enum_range(NULL::customer_type)) AS t;

CREATE OR REPLACE FUNCTION assign_customer_code() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE seq integer;
BEGIN
  UPDATE customer_code_seq SET last_seq = last_seq + 1 WHERE code_type = NEW.customer_type RETURNING last_seq INTO seq;
  NEW.customer_code := NEW.customer_type::text || '-' || lpad(seq::text, 4, '0');
  RETURN NEW;
END $$;

-- Stage 4b-2 — Berita Acara (BA) after a signed FAB, OTC invoices from the BA, and work orders (SPK).

-- A BA follows its FAB (parent); one live BA per FAB.
ALTER TABLE service_docs ADD COLUMN parent_id uuid REFERENCES service_docs(id);
CREATE INDEX service_docs_parent_idx ON service_docs (parent_id);
CREATE UNIQUE INDEX service_docs_one_ba ON service_docs (parent_id) WHERE doc_kind = 'BA' AND status <> 'CANCELLED';

-- OTC invoices generated from a signed BA point back at it (no duplicates).
ALTER TABLE billing_documents ADD COLUMN source_doc_id uuid REFERENCES service_docs(id);
CREATE INDEX billing_documents_source_doc_idx ON billing_documents (source_doc_id);

-- Work orders (SPK): installation work for teknisi, or work by a vendor recorded by NOC.
CREATE TABLE work_orders (
    id             uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    wo_number      text UNIQUE,
    ba_id          uuid REFERENCES service_docs(id),
    customer_id    uuid NOT NULL REFERENCES customers(id),
    executor       text NOT NULL CHECK (executor IN ('TEKNISI', 'VENDOR')),
    vendor_name    text,
    vendor_pic     text,
    vendor_phone   text,
    scheduled_at   timestamptz,
    -- Snapshot of the installation site, so the work order stays readable without prices or customer records.
    site_address   text NOT NULL DEFAULT '',
    site_pic       text NOT NULL DEFAULT '',
    site_phone     text NOT NULL DEFAULT '',
    instructions   text,
    -- ASSIGNED → ON_THE_WAY → ON_SITE → DONE; or CANCELLED.
    status         text NOT NULL DEFAULT 'ASSIGNED' CHECK (status IN ('ASSIGNED', 'ON_THE_WAY', 'ON_SITE', 'DONE', 'CANCELLED')),
    report_notes   text,
    device_sn      text,
    device_ip      text,
    started_at     timestamptz,
    arrived_at     timestamptz,
    completed_at   timestamptz,
    completed_by   uuid REFERENCES users(id),
    created_by     uuid REFERENCES users(id),
    created_at     timestamptz NOT NULL DEFAULT now(),
    updated_at     timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX work_orders_ba_idx ON work_orders (ba_id);
CREATE INDEX work_orders_customer_idx ON work_orders (customer_id);
CREATE TRIGGER work_orders_touch BEFORE UPDATE ON work_orders FOR EACH ROW EXECUTE FUNCTION touch_updated_at();

CREATE TABLE work_order_assignees (
    work_order_id uuid NOT NULL REFERENCES work_orders(id) ON DELETE CASCADE,
    user_id       uuid NOT NULL REFERENCES users(id),
    PRIMARY KEY (work_order_id, user_id)
);
CREATE INDEX work_order_assignees_user_idx ON work_order_assignees (user_id);

CREATE TABLE work_order_files (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    work_order_id uuid NOT NULL REFERENCES work_orders(id) ON DELETE CASCADE,
    kind          text NOT NULL CHECK (kind IN ('PHOTO', 'REPORT')),
    path          text NOT NULL,
    mime          text NOT NULL,
    original_name text NOT NULL,
    size          bigint NOT NULL,
    uploaded_by   uuid REFERENCES users(id),
    created_at    timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX work_order_files_wo_idx ON work_order_files (work_order_id);

CREATE TABLE work_order_counters (
    doc_year  smallint NOT NULL,
    doc_month smallint NOT NULL,
    last_seq  integer NOT NULL,
    PRIMARY KEY (doc_year, doc_month)
);

-- SPK/ATT/26/XII/0001 (sequence per month).
CREATE OR REPLACE FUNCTION assign_work_order_number() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE y smallint; m smallint; seq integer;
  romans text[] := ARRAY['I','II','III','IV','V','VI','VII','VIII','IX','X','XI','XII'];
BEGIN
  y := extract(year FROM now()); m := extract(month FROM now());
  INSERT INTO work_order_counters(doc_year, doc_month, last_seq) VALUES (y, m, 1)
  ON CONFLICT (doc_year, doc_month) DO UPDATE SET last_seq = work_order_counters.last_seq + 1
  RETURNING last_seq INTO seq;
  NEW.wo_number := 'SPK/ATT/' || lpad((y % 100)::text, 2, '0') || '/' || romans[m] || '/' || lpad(seq::text, 4, '0');
  RETURN NEW;
END $$;
CREATE TRIGGER work_orders_number BEFORE INSERT ON work_orders FOR EACH ROW EXECUTE FUNCTION assign_work_order_number();

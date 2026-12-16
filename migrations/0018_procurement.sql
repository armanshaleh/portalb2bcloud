-- Stage 5 — procurement: vendors, purchase orders (approval ≤ Rp1 jt CTO / > Rp1 jt Direktur), PDF + email to the
-- vendor, vendor confirmation, receipt (BAST vendor), vendor invoice matching and payment; CAPEX/OPEX/HPP per line.

CREATE TABLE vendors (
    id                 uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    vendor_code        text UNIQUE,
    name               text NOT NULL,
    npwp               text,
    is_pkp             boolean NOT NULL DEFAULT true,
    address            text,
    pic_name           text,
    email              text,
    phone              text,
    bank_name          text,
    bank_account_name  text,
    bank_account_no    text,
    payment_terms_days smallint NOT NULL DEFAULT 30,
    notes              text,
    archived_at        timestamptz,
    created_at         timestamptz NOT NULL DEFAULT now(),
    updated_at         timestamptz NOT NULL DEFAULT now()
);
CREATE SEQUENCE vendor_code_seq;
CREATE OR REPLACE FUNCTION assign_vendor_code() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  NEW.vendor_code := 'VND-' || lpad(nextval('vendor_code_seq')::text, 4, '0');
  RETURN NEW;
END $$;
CREATE TRIGGER vendors_code BEFORE INSERT ON vendors FOR EACH ROW EXECUTE FUNCTION assign_vendor_code();
CREATE TRIGGER vendors_touch BEFORE UPDATE ON vendors FOR EACH ROW EXECUTE FUNCTION touch_updated_at();

CREATE TABLE purchase_orders (
    id                  uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    po_number           text UNIQUE,
    vendor_id           uuid NOT NULL REFERENCES vendors(id),
    -- DRAFT → PENDING_APPROVAL → APPROVED → SENT → CONFIRMED → RECEIVED → BILLED → PAID; or CANCELLED.
    status              text NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT', 'PENDING_APPROVAL', 'APPROVED', 'SENT', 'CONFIRMED', 'RECEIVED', 'BILLED', 'PAID', 'CANCELLED')),
    service_line        service_line,
    order_date          date NOT NULL DEFAULT current_date,
    delivery_date       date,
    payment_terms       text,
    attn                text,
    notes               text,
    -- Links for margins: the customer's quotation (HPP of a Managed sale) or a customer service (OPEX).
    quotation_id        uuid REFERENCES billing_documents(id),
    service_id          uuid REFERENCES user_services(id),
    with_vat            boolean NOT NULL DEFAULT true,
    subtotal            bigint NOT NULL DEFAULT 0,
    dpp                 bigint NOT NULL DEFAULT 0,
    vat                 bigint NOT NULL DEFAULT 0,
    total               bigint NOT NULL DEFAULT 0,
    revision_note       text,
    approved_by         uuid REFERENCES users(id),
    approved_name       text,
    approved_at         timestamptz,
    sent_at             timestamptz,
    confirmed_at        timestamptz,
    received_at         timestamptz,
    received_note       text,
    vendor_invoice_no   text,
    vendor_invoice_date date,
    vendor_invoice_amount bigint,
    invoice_match_note  text,
    paid_at             date,
    paid_amount         bigint,
    paid_ref            text,
    created_by          uuid REFERENCES users(id),
    created_at          timestamptz NOT NULL DEFAULT now(),
    updated_at          timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX purchase_orders_vendor_idx ON purchase_orders (vendor_id);
CREATE INDEX purchase_orders_quotation_idx ON purchase_orders (quotation_id);
CREATE INDEX purchase_orders_service_idx ON purchase_orders (service_id);
CREATE TRIGGER purchase_orders_touch BEFORE UPDATE ON purchase_orders FOR EACH ROW EXECUTE FUNCTION touch_updated_at();

CREATE TABLE po_items (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    po_id       uuid NOT NULL REFERENCES purchase_orders(id) ON DELETE CASCADE,
    description text NOT NULL,
    quantity    numeric(12, 2) NOT NULL DEFAULT 1,
    unit_price  bigint NOT NULL DEFAULT 0,
    amount      bigint NOT NULL DEFAULT 0,
    -- CAPEX: own equipment · OPEX: recurring costs · HPP: goods resold to a customer.
    cost_class  text NOT NULL CHECK (cost_class IN ('CAPEX', 'OPEX', 'HPP')),
    -- OPEX that repeats every month (rack, bandwidth, dark fiber): counted in the monthly commitment.
    monthly     boolean NOT NULL DEFAULT false,
    sort_order  integer NOT NULL DEFAULT 0
);
CREATE INDEX po_items_po_idx ON po_items (po_id);

CREATE TABLE po_files (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    po_id         uuid NOT NULL REFERENCES purchase_orders(id) ON DELETE CASCADE,
    kind          text NOT NULL CHECK (kind IN ('CONFIRMATION', 'RECEIPT', 'VENDOR_INVOICE', 'PAYMENT')),
    path          text NOT NULL,
    mime          text NOT NULL,
    original_name text NOT NULL,
    size          bigint NOT NULL,
    uploaded_by   uuid REFERENCES users(id),
    created_at    timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX po_files_po_idx ON po_files (po_id);

CREATE TABLE po_counters (
    doc_year  smallint NOT NULL,
    doc_month smallint NOT NULL,
    last_seq  integer NOT NULL,
    PRIMARY KEY (doc_year, doc_month)
);

-- PO/ATT/26/XII/0001 (sequence per month).
CREATE OR REPLACE FUNCTION assign_po_number() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE y smallint; m smallint; seq integer;
  romans text[] := ARRAY['I','II','III','IV','V','VI','VII','VIII','IX','X','XI','XII'];
BEGIN
  y := extract(year FROM now()); m := extract(month FROM now());
  INSERT INTO po_counters(doc_year, doc_month, last_seq) VALUES (y, m, 1)
  ON CONFLICT (doc_year, doc_month) DO UPDATE SET last_seq = po_counters.last_seq + 1
  RETURNING last_seq INTO seq;
  NEW.po_number := 'PO/ATT/' || lpad((y % 100)::text, 2, '0') || '/' || romans[m] || '/' || lpad(seq::text, 4, '0');
  RETURN NEW;
END $$;
CREATE TRIGGER purchase_orders_number BEFORE INSERT ON purchase_orders FOR EACH ROW EXECUTE FUNCTION assign_po_number();

-- Stage 4b — service documents (FAB now; BA, SPK, BAA, BAST, PKS follow) generated from customer data.
CREATE TABLE service_docs (
    id                   uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    doc_kind             text NOT NULL CHECK (doc_kind IN ('FAB', 'BA', 'SPK', 'BAA', 'BAST', 'PKS', 'BAP')),
    doc_number           text UNIQUE,
    customer_id          uuid NOT NULL REFERENCES customers(id),
    quotation_id         uuid REFERENCES billing_documents(id),
    service_line         service_line,
    -- DRAFT (customer/staff complete it) → PENDING_APPROVAL → APPROVED (PDF issued) → SIGNED; or CANCELLED.
    status               text NOT NULL DEFAULT 'DRAFT' CHECK (status IN ('DRAFT', 'PENDING_APPROVAL', 'APPROVED', 'SIGNED', 'CANCELLED')),
    -- Kind-specific fields, e.g. FAB: installation address, site PIC and phone.
    data                 jsonb NOT NULL DEFAULT '{}',
    revision_note        text,
    approved_by          uuid REFERENCES users(id),
    approved_at          timestamptz,
    signed_at            timestamptz,
    signed_via           text CHECK (signed_via IN ('PORTAL', 'STAFF')),
    signed_name          text,
    signed_path          text,
    signed_mime          text,
    signed_original_name text,
    signed_size          bigint,
    signed_by            uuid REFERENCES users(id),
    created_by           uuid REFERENCES users(id),
    created_at           timestamptz NOT NULL DEFAULT now(),
    updated_at           timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX service_docs_customer_idx ON service_docs (customer_id);
CREATE INDEX service_docs_quotation_idx ON service_docs (quotation_id);
-- One live FAB per quotation.
CREATE UNIQUE INDEX service_docs_one_fab ON service_docs (quotation_id) WHERE doc_kind = 'FAB' AND status <> 'CANCELLED';

CREATE TABLE service_doc_counters (
    doc_kind      text NOT NULL,
    customer_type customer_type NOT NULL,
    doc_year      smallint NOT NULL,
    doc_month     smallint NOT NULL,
    last_seq      integer NOT NULL,
    PRIMARY KEY (doc_kind, customer_type, doc_year, doc_month)
);

-- FAB-ENT/ATT/26/XII/0001 (sequence per kind, customer type and month).
CREATE OR REPLACE FUNCTION assign_service_doc_number() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE ctype customer_type; y smallint; m smallint; seq integer;
  romans text[] := ARRAY['I','II','III','IV','V','VI','VII','VIII','IX','X','XI','XII'];
BEGIN
  SELECT customer_type INTO ctype FROM customers WHERE id = NEW.customer_id;
  y := extract(year FROM now()); m := extract(month FROM now());
  INSERT INTO service_doc_counters(doc_kind, customer_type, doc_year, doc_month, last_seq) VALUES (NEW.doc_kind, ctype, y, m, 1)
  ON CONFLICT (doc_kind, customer_type, doc_year, doc_month) DO UPDATE SET last_seq = service_doc_counters.last_seq + 1
  RETURNING last_seq INTO seq;
  NEW.doc_number := NEW.doc_kind || '-' || ctype::text || '/ATT/' || lpad((y % 100)::text, 2, '0') || '/' || romans[m] || '/' || lpad(seq::text, 4, '0');
  RETURN NEW;
END $$;
CREATE TRIGGER service_docs_number BEFORE INSERT ON service_docs FOR EACH ROW EXECUTE FUNCTION assign_service_doc_number();
CREATE TRIGGER service_docs_touch BEFORE UPDATE ON service_docs FOR EACH ROW EXECUTE FUNCTION touch_updated_at();

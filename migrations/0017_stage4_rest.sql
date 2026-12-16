-- Stage 4b-3 … 4e — BAA, trial, BAST, PKS; Cloud orders and Managed projects; staff signature templates;
-- payment promises, suspend tasks, early-termination penalties and Managed follow-ups.

-- Invoices generated from a document instalment: one per (document, instalment).
ALTER TABLE billing_documents ADD COLUMN source_termin smallint;
CREATE UNIQUE INDEX billing_documents_source_termin ON billing_documents (source_doc_id, source_termin) WHERE source_doc_id IS NOT NULL AND source_termin IS NOT NULL;
UPDATE billing_documents b SET source_termin = x.n
  FROM (SELECT id, row_number() OVER (PARTITION BY source_doc_id ORDER BY due_date, created_at) AS n FROM billing_documents WHERE source_doc_id IS NOT NULL) x
 WHERE b.id = x.id;

-- One live BAA, BAST and PKS per root document (BA) and one PKS per Cloud quotation.
CREATE UNIQUE INDEX service_docs_one_baa ON service_docs (parent_id) WHERE doc_kind = 'BAA' AND status <> 'CANCELLED';
CREATE UNIQUE INDEX service_docs_one_bast ON service_docs (parent_id) WHERE doc_kind = 'BAST' AND status <> 'CANCELLED';
CREATE UNIQUE INDEX service_docs_one_pks_ba ON service_docs (parent_id) WHERE doc_kind = 'PKS' AND status <> 'CANCELLED' AND parent_id IS NOT NULL;
CREATE UNIQUE INDEX service_docs_one_pks_quote ON service_docs (quotation_id) WHERE doc_kind = 'PKS' AND status <> 'CANCELLED' AND parent_id IS NULL;
-- A Managed project starts with its own BA (payment terms), without a FAB.
CREATE UNIQUE INDEX service_docs_one_root_ba ON service_docs (quotation_id) WHERE doc_kind = 'BA' AND status <> 'CANCELLED' AND parent_id IS NULL;

-- Services created by the document flow remember their quotation and contract.
ALTER TABLE user_services
  ADD COLUMN quotation_id uuid REFERENCES billing_documents(id),
  ADD COLUMN contract_months smallint,
  ADD COLUMN contract_end date;
CREATE INDEX user_services_quotation_idx ON user_services (quotation_id);

-- Staff signature templates (private files, printed only on approved documents).
ALTER TABLE users ADD COLUMN signature_path text, ADD COLUMN signature_updated_at timestamptz;
ALTER TABLE service_docs ADD COLUMN approved_name text;

-- Payment promises postpone the suspend task until their date.
CREATE TABLE payment_promises (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    customer_id  uuid NOT NULL REFERENCES customers(id),
    promise_date date NOT NULL,
    note         text,
    created_by   uuid REFERENCES users(id),
    created_at   timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX payment_promises_customer_idx ON payment_promises (customer_id, promise_date);

-- NOC tasks: "needs suspend" after three unpaid months (services are switched off by hand).
CREATE TABLE noc_tasks (
    id          uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    kind        text NOT NULL CHECK (kind IN ('SUSPEND')),
    customer_id uuid NOT NULL REFERENCES customers(id),
    status      text NOT NULL DEFAULT 'OPEN' CHECK (status IN ('OPEN', 'DONE', 'DISMISSED')),
    detail      text,
    closed_by   uuid REFERENCES users(id),
    closed_at   timestamptz,
    created_at  timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX noc_tasks_one_open ON noc_tasks (kind, customer_id) WHERE status = 'OPEN';

-- Sales follow-up reminders (Wise Managed: 3 months after the BAST).
CREATE TABLE sales_followups (
    id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    customer_id  uuid NOT NULL REFERENCES customers(id),
    source_doc_id uuid REFERENCES service_docs(id),
    due_date     date NOT NULL,
    note         text,
    notified_at  timestamptz,
    done_at      timestamptz,
    done_by      uuid REFERENCES users(id),
    created_at   timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX sales_followups_one_per_doc ON sales_followups (source_doc_id) WHERE source_doc_id IS NOT NULL;

-- Stage 3 — Sales: prospects, quotations (SPH) for prospects, customer acceptance and invitations.

CREATE TABLE prospects (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    customer_type customer_type NOT NULL,
    name          text NOT NULL,
    email         text NOT NULL CHECK (email = lower(email)),
    phone         text NOT NULL,
    notes         text,
    -- OPEN → INVITED (quotation accepted, invitation sent) → CONVERTED (registered); or LOST.
    status        text NOT NULL DEFAULT 'OPEN' CHECK (status IN ('OPEN', 'INVITED', 'CONVERTED', 'LOST')),
    customer_id   uuid REFERENCES customers(id),
    invitation_id uuid REFERENCES client_invitations(id),
    created_by    uuid REFERENCES users(id),
    created_at    timestamptz NOT NULL DEFAULT now(),
    updated_at    timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX prospects_email_idx ON prospects (email);
CREATE INDEX prospects_status_idx ON prospects (status);

-- A quotation can be addressed to a prospect that has no customer account yet.
ALTER TABLE billing_documents ALTER COLUMN customer_id DROP NOT NULL;
ALTER TABLE billing_documents
    ADD COLUMN prospect_id uuid REFERENCES prospects(id),
    ADD COLUMN sent_at timestamptz,
    -- Public link sent with the quotation (only its SHA-256 is stored).
    ADD COLUMN accept_token_hash text UNIQUE,
    -- Customer acceptance: PORTAL (customer account), LINK (emailed link) or STAFF (signed copy uploaded by staff).
    ADD COLUMN accepted_at timestamptz,
    ADD COLUMN accepted_via text CHECK (accepted_via IN ('PORTAL', 'LINK', 'STAFF')),
    ADD COLUMN accepted_name text;
ALTER TABLE billing_documents ADD CONSTRAINT billing_documents_recipient
    CHECK (customer_id IS NOT NULL OR (prospect_id IS NOT NULL AND doc_type = 'QUO'));

-- Signed quotations from prospects are stored before there is a customer.
ALTER TABLE billing_attachments ALTER COLUMN customer_id DROP NOT NULL;

ALTER TABLE client_invitations
    ADD COLUMN prospect_id uuid REFERENCES prospects(id),
    ADD COLUMN phone text;

-- Document numbers take the customer type from the customer, or from the prospect.
CREATE OR REPLACE FUNCTION assign_billing_number() RETURNS trigger LANGUAGE plpgsql AS $$
DECLARE ctype customer_type; y smallint; m smallint; seq integer;
  romans text[] := ARRAY['I','II','III','IV','V','VI','VII','VIII','IX','X','XI','XII'];
BEGIN
  IF NEW.customer_id IS NOT NULL THEN
    SELECT customer_type INTO ctype FROM customers WHERE id = NEW.customer_id;
  ELSE
    SELECT customer_type INTO ctype FROM prospects WHERE id = NEW.prospect_id;
  END IF;
  y := extract(year FROM NEW.issue_date); m := extract(month FROM NEW.issue_date);
  INSERT INTO billing_doc_counters(doc_type, customer_type, doc_year, doc_month, last_seq) VALUES (NEW.doc_type, ctype, y, m, 1)
  ON CONFLICT (doc_type, customer_type, doc_year, doc_month) DO UPDATE SET last_seq = billing_doc_counters.last_seq + 1
  RETURNING last_seq INTO seq;
  NEW.doc_number := NEW.doc_type::text || '-' || ctype::text || '/ATT/' || lpad((y % 100)::text, 2, '0') || '/' || romans[m] || '/' || lpad(seq::text, 4, '0');
  RETURN NEW;
END $$;

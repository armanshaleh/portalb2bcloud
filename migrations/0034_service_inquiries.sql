-- Service Inquiry (kanvas): permintaan pelanggan terdaftar untuk kebutuhan di luar katalog. Tanpa nomor dokumen.
CREATE TABLE IF NOT EXISTS service_inquiries (
    id            uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    customer_id   uuid NOT NULL REFERENCES customers(id),
    created_by    uuid REFERENCES users(id),
    service_line  service_line NOT NULL,
    need          text NOT NULL,
    location      text NOT NULL DEFAULT '',
    target        text NOT NULL DEFAULT '',
    attachment_path text,
    attachment_mime text,
    attachment_name text,
    status        text NOT NULL DEFAULT 'OPEN' CHECK (status IN ('OPEN', 'QUOTED', 'REJECTED')),
    review_note   text,
    quotation_id  uuid REFERENCES billing_documents(id),
    reviewed_by   uuid REFERENCES users(id),
    reviewed_at   timestamptz,
    created_at    timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX IF NOT EXISTS service_inquiries_status_idx ON service_inquiries (status, created_at DESC);
CREATE INDEX IF NOT EXISTS service_inquiries_customer_idx ON service_inquiries (customer_id, created_at DESC);

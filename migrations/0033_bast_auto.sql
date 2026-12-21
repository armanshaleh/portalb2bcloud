-- BAST otomatis setelah uji coba (Wise Network): tanda tangan lewat sistem.
ALTER TABLE service_docs DROP CONSTRAINT IF EXISTS service_docs_signed_via_check;
ALTER TABLE service_docs ADD CONSTRAINT service_docs_signed_via_check CHECK (signed_via IN ('PORTAL', 'STAFF', 'AUTO'));

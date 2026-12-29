-- Faktur tagihan perusahaan senilai Rp10 juta ke atas (termasuk PPN) dikenai bea meterai Rp10.000.
-- Di database supaya berlaku untuk semua jalur pembuat faktur (manual, termin, bulanan, denda).
CREATE OR REPLACE FUNCTION apply_invoice_stamp_duty() RETURNS trigger AS $$
DECLARE stamp bigint := 0;
BEGIN
    IF NEW.doc_type::text = 'INV' THEN
        IF NEW.subtotal + NEW.vat >= 10000000
           AND EXISTS (SELECT 1 FROM customers WHERE id = NEW.customer_id AND customer_type::text = 'ENT') THEN
            stamp := 10000;
        END IF;
        NEW.stamp_duty := stamp;
        NEW.total := NEW.subtotal + NEW.vat + stamp;
    END IF;
    RETURN NEW;
END $$ LANGUAGE plpgsql;

DROP TRIGGER IF EXISTS billing_documents_stamp ON billing_documents;
CREATE TRIGGER billing_documents_stamp BEFORE INSERT OR UPDATE OF subtotal, vat, total ON billing_documents
    FOR EACH ROW EXECUTE FUNCTION apply_invoice_stamp_duty();

-- Faktur yang belum terbit ikut dihitung ulang; yang sudah terbit tidak diubah.
UPDATE billing_documents SET total = total WHERE doc_type::text = 'INV' AND status::text IN ('PENDING_APPROVAL', 'REJECTED');

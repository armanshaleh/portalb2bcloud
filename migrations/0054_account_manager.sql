-- Satu pelanggan satu manajer akun. Berpindah hanya lewat "Pindahkan" (C level / Direktur);
-- dokumen lama tetap mencetak manajer akun saat dokumen itu dibuat.
ALTER TABLE customers ADD COLUMN account_manager_id uuid REFERENCES users(id) ON DELETE SET NULL;
ALTER TABLE prospects ADD COLUMN account_manager_id uuid REFERENCES users(id) ON DELETE SET NULL;
ALTER TABLE client_invitations ADD COLUMN account_manager_id uuid REFERENCES users(id) ON DELETE SET NULL;
ALTER TABLE service_docs ADD COLUMN account_manager_id uuid REFERENCES users(id) ON DELETE SET NULL;
ALTER TABLE work_orders ADD COLUMN account_manager_id uuid REFERENCES users(id) ON DELETE SET NULL;

-- Isi awal: pembuat penawaran terakhir, kalau belum ada maka yang mengundang.
UPDATE prospects SET account_manager_id = created_by;
UPDATE client_invitations i SET account_manager_id = COALESCE((SELECT p.account_manager_id FROM prospects p WHERE p.id = i.prospect_id), i.invited_by);
UPDATE customers c SET account_manager_id = COALESCE(
    (SELECT d.created_by FROM billing_documents d WHERE d.customer_id = c.id AND d.doc_type = 'QUO' AND d.created_by IS NOT NULL ORDER BY d.created_at DESC LIMIT 1),
    (SELECT i.account_manager_id FROM client_invitations i WHERE i.email = c.verified_email AND i.account_manager_id IS NOT NULL ORDER BY i.created_at DESC LIMIT 1),
    (SELECT p.account_manager_id FROM prospects p WHERE p.customer_id = c.id OR p.email = c.verified_email ORDER BY p.created_at DESC LIMIT 1));
UPDATE service_docs s SET account_manager_id = (SELECT d.created_by FROM billing_documents d WHERE d.id = s.quotation_id);
UPDATE work_orders w SET account_manager_id = (SELECT c.account_manager_id FROM customers c WHERE c.id = w.customer_id);

CREATE INDEX customers_am_idx ON customers (account_manager_id);
CREATE INDEX prospects_am_idx ON prospects (account_manager_id);

CREATE FUNCTION am_default() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF NEW.account_manager_id IS NOT NULL THEN RETURN NEW; END IF;
    IF TG_TABLE_NAME = 'prospects' THEN
        NEW.account_manager_id := NEW.created_by;
    ELSIF TG_TABLE_NAME = 'client_invitations' THEN
        NEW.account_manager_id := COALESCE((SELECT account_manager_id FROM prospects WHERE id = NEW.prospect_id), NEW.invited_by);
    ELSIF TG_TABLE_NAME = 'customers' THEN
        NEW.account_manager_id := COALESCE(
            (SELECT account_manager_id FROM client_invitations WHERE email = NEW.verified_email AND revoked_at IS NULL ORDER BY created_at DESC LIMIT 1),
            (SELECT account_manager_id FROM prospects WHERE email = NEW.verified_email ORDER BY created_at DESC LIMIT 1));
    ELSE
        NEW.account_manager_id := (SELECT account_manager_id FROM customers WHERE id = NEW.customer_id);
    END IF;
    RETURN NEW;
END $$;

CREATE TRIGGER am_default BEFORE INSERT ON prospects FOR EACH ROW EXECUTE FUNCTION am_default();
CREATE TRIGGER am_default BEFORE INSERT ON client_invitations FOR EACH ROW EXECUTE FUNCTION am_default();
CREATE TRIGGER am_default BEFORE INSERT ON customers FOR EACH ROW EXECUTE FUNCTION am_default();
CREATE TRIGGER am_default BEFORE INSERT ON service_docs FOR EACH ROW EXECUTE FUNCTION am_default();
CREATE TRIGGER am_default BEFORE INSERT ON work_orders FOR EACH ROW EXECUTE FUNCTION am_default();

-- Pelanggan yang belum punya manajer akun diambil alih sales pertama yang membuatkan penawaran.
CREATE FUNCTION am_from_quote() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    UPDATE customers SET account_manager_id = NEW.created_by
     WHERE id = NEW.customer_id AND account_manager_id IS NULL
       AND EXISTS (SELECT 1 FROM users u WHERE u.id = NEW.created_by AND 'SALES' = ANY(u.divisions));
    RETURN NEW;
END $$;
CREATE TRIGGER am_from_quote AFTER INSERT ON billing_documents FOR EACH ROW WHEN (NEW.doc_type = 'QUO') EXECUTE FUNCTION am_from_quote();

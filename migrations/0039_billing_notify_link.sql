-- Notifikasi dokumen tagihan baru: tautan langsung ke dokumennya. Penawaran dan faktur tagihan punya email
-- sendiri (kanvas e-quo, e-inv), jadi notifikasinya tidak dikirim ulang lewat email (emailed_at diisi).
CREATE OR REPLACE FUNCTION notify_billing_release() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.status IN ('APPROVED','SENT') AND OLD.status IN ('PENDING_APPROVAL','REJECTED') THEN
    INSERT INTO notifications(user_id, title, body, link, emailed_at)
    SELECT c.user_id, 'New document: ' || NEW.doc_number, 'Total ' || to_char(NEW.total, 'FM999G999G999G990') || ' IDR',
           '/user/billing/' || NEW.id::text, CASE WHEN NEW.doc_type IN ('QUO', 'INV') THEN now() END
    FROM customers c WHERE c.id = NEW.customer_id;
  END IF;
  RETURN NEW;
END $$;

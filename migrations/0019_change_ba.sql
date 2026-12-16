-- BA ke-2: service change (upgrade / downgrade) recorded as another Berita Acara.

-- A quotation may be marked as a change of an existing service.
ALTER TABLE billing_documents ADD COLUMN change_service_id uuid REFERENCES user_services(id);

-- A signed change with a future effective date waits on the service until that date.
ALTER TABLE user_services
  ADD COLUMN pending_name text,
  ADD COLUMN pending_price bigint,
  ADD COLUMN pending_from date,
  ADD COLUMN pending_doc_id uuid REFERENCES service_docs(id);

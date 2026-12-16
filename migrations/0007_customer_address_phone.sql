-- Billing address and phone printed under "Bill to" on documents.
ALTER TABLE customers ADD COLUMN address text, ADD COLUMN phone text;
-- Existing customers: start from the billing contact's phone.
UPDATE customers c SET phone = cc.phone
  FROM customer_contacts cc
 WHERE cc.customer_id = c.id AND cc.contact_type = 'BILLING' AND cc.phone IS NOT NULL AND c.phone IS NULL;

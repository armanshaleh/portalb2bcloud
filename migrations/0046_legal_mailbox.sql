-- Mailbox Legal (legal@): SOF, SPK, SAC, SHC, MSA.
ALTER TABLE email_outbox DROP CONSTRAINT IF EXISTS email_outbox_mailbox_check;
ALTER TABLE email_outbox ADD CONSTRAINT email_outbox_mailbox_check CHECK (mailbox IN ('billing', 'sales', 'finance', 'procurement', 'legal'));

-- Outgoing email queue: every email waits here and is sent in the background, at most one per account every
-- N seconds (Settings → Email accounts). Body and attachment are cleared once the email is sent.
CREATE TABLE email_outbox (
    id              uuid PRIMARY KEY DEFAULT gen_random_uuid(),
    mailbox         text CHECK (mailbox IN ('billing', 'sales', 'finance', 'procurement')),
    to_addr         text NOT NULL,
    subject         text NOT NULL,
    body            text NOT NULL,
    reply_to        text,
    attachment_name text,
    attachment_mime text,
    attachment      bytea,
    actor_id        uuid REFERENCES users(id) ON DELETE SET NULL,
    actor_email     text,
    status          text NOT NULL DEFAULT 'QUEUED' CHECK (status IN ('QUEUED', 'SENT', 'FAILED')),
    via             text,
    -- Lower goes first: 1 password reset, 2 invitation, 3 business documents, 9 notifications.
    priority        smallint NOT NULL DEFAULT 5,
    attempts        integer NOT NULL DEFAULT 0,
    last_error      text,
    next_attempt_at timestamptz NOT NULL DEFAULT now(),
    created_at      timestamptz NOT NULL DEFAULT now(),
    sent_at         timestamptz
);
CREATE INDEX email_outbox_due_idx ON email_outbox (status, priority, next_attempt_at);
CREATE INDEX email_outbox_created_idx ON email_outbox (created_at DESC);

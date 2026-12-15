-- Wise Cloud portal — PostgreSQL schema (self-hosted, no Supabase).
-- Ported from drizzle/migrations 0000–0008. Access control that used to live in RLS
-- policies is enforced by the Rust application; invariants that must hold no matter
-- who writes (numbering, guards, notifications) stay in database triggers.

CREATE TYPE app_role AS ENUM ('superuser','admin','operator','client');
CREATE TYPE customer_type AS ENUM ('ENT','IND');
CREATE TYPE customer_status AS ENUM ('PENDING_VERIFICATION','VERIFIED','REJECTED','SUSPENDED');
CREATE TYPE contact_type AS ENUM ('BILLING','TECHNICAL');
CREATE TYPE bank_account_type AS ENUM ('CORPORATE','PERSONAL');
CREATE TYPE legal_doc_type AS ENUM ('NPWP','NIB','SK_KEMENKUMHAM','AKTA','KTP_DIRECTOR','KTP','PROOF_OF_TRANSFER','PPH23_CERTIFICATE','AUTHORIZATION_LETTER','OTHER');
CREATE TYPE legal_doc_status AS ENUM ('PENDING','VERIFIED','REJECTED');
CREATE TYPE service_status AS ENUM ('PENDING_ACTIVATION','ACTIVE','SUSPENDED','TERMINATED');
CREATE TYPE billing_cycle AS ENUM ('MONTHLY','QUARTERLY','ANNUALLY');
CREATE TYPE product_category AS ENUM ('COLOCATION','DEDICATED_INTERNET','CLOUD_SERVER','OTHER');
CREATE TYPE monitor_status AS ENUM ('UP','DOWN','DEGRADED','MAINTENANCE','PENDING');
CREATE TYPE announcement_category AS ENUM ('MAINTENANCE','NETWORK_UPGRADE','INCIDENT','GENERAL');
CREATE TYPE billing_doc_type AS ENUM ('QUO','INV','PO','FMO','REC');
CREATE TYPE billing_doc_status AS ENUM ('PENDING_APPROVAL','APPROVED','REJECTED','SENT','PAID','CANCELLED');
CREATE TYPE ticket_category AS ENUM ('GENERAL','TECHNICAL','VISIT_DC','GOODS_IN','GOODS_OUT','REACTIVATION','BILLING');
CREATE TYPE ticket_status AS ENUM ('OPEN','IN_PROGRESS','APPROVED','REJECTED','CLOSED');
CREATE TYPE payment_kind AS ENUM ('PROOF_OF_TRANSFER','PPH23_CERTIFICATE','SIGNED_DOCUMENT');

-- ───────────── Identity (replaces Supabase auth.users) ─────────────
CREATE TABLE users (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  email text NOT NULL,
  password_hash text,
  full_name text NOT NULL DEFAULT '',
  disabled_at timestamptz,
  last_sign_in_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT users_email_lower CHECK (email = lower(email))
);
CREATE UNIQUE INDEX users_email_key ON users(email);

CREATE TABLE sessions (
  token_hash text PRIMARY KEY,
  user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  remember boolean NOT NULL DEFAULT false,
  created_at timestamptz NOT NULL DEFAULT now(),
  last_seen_at timestamptz NOT NULL DEFAULT now(),
  expires_at timestamptz NOT NULL,
  ip text,
  user_agent text
);
CREATE INDEX sessions_user_idx ON sessions(user_id);
CREATE INDEX sessions_expires_idx ON sessions(expires_at);

CREATE TABLE password_resets (
  token_hash text PRIMARY KEY,
  user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  expires_at timestamptz NOT NULL,
  used_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE user_roles (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  role app_role NOT NULL,
  UNIQUE (user_id, role)
);

-- ───────────── Customers / KYC ─────────────
CREATE TABLE customer_code_counters (
  code_year smallint NOT NULL,
  code_type customer_type NOT NULL,
  last_seq integer NOT NULL DEFAULT 0,
  PRIMARY KEY (code_year, code_type)
);

CREATE TABLE customers (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id uuid NOT NULL UNIQUE REFERENCES users(id),
  customer_code text NOT NULL UNIQUE,
  customer_type customer_type NOT NULL,
  status customer_status NOT NULL DEFAULT 'PENDING_VERIFICATION',
  company_name text,
  npwp_number text,
  nib_number text,
  kemenkumham_sk text,
  director_name text,
  director_ktp_number text,
  full_name text,
  ktp_number text,
  verified_email text NOT NULL,
  rejection_reason text,
  verified_at timestamptz,
  verified_by uuid REFERENCES users(id),
  archived_at timestamptz,
  archived_by uuid REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT customers_ent_fields CHECK (customer_type = 'IND' OR (company_name IS NOT NULL AND npwp_number IS NOT NULL)),
  CONSTRAINT customers_ind_fields CHECK (customer_type = 'ENT' OR (full_name IS NOT NULL AND ktp_number IS NOT NULL))
);
CREATE INDEX customers_status_idx ON customers(status);
CREATE INDEX customers_archived_at_idx ON customers(archived_at);
CREATE INDEX customers_email_idx ON customers(verified_email);

CREATE TABLE customer_contacts (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
  contact_type contact_type NOT NULL,
  name text NOT NULL,
  email text NOT NULL,
  phone text,
  position text,
  created_at timestamptz NOT NULL DEFAULT now(),
  UNIQUE (customer_id, contact_type)
);

CREATE TABLE bank_accounts (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
  account_type bank_account_type NOT NULL,
  bank_name text NOT NULL,
  account_number text NOT NULL,
  account_name text NOT NULL,
  is_primary boolean NOT NULL DEFAULT true,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX bank_accounts_customer_idx ON bank_accounts(customer_id);

CREATE TABLE legal_documents (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
  doc_type legal_doc_type NOT NULL,
  storage_path text NOT NULL,
  original_name text NOT NULL,
  mime_type text NOT NULL,
  file_size bigint NOT NULL,
  status legal_doc_status NOT NULL DEFAULT 'PENDING',
  reviewed_by uuid REFERENCES users(id),
  reviewed_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now(),
  UNIQUE (customer_id, doc_type)
);

CREATE TABLE admin_notes (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
  author_id uuid REFERENCES users(id),
  author_email text,
  note text NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX admin_notes_customer_idx ON admin_notes(customer_id);

-- ───────────── Catalogue & services (money = whole rupiah, BIGINT) ─────────────
CREATE TABLE products (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  code text NOT NULL UNIQUE,
  name text NOT NULL,
  category product_category NOT NULL DEFAULT 'OTHER',
  description text,
  unit_price bigint NOT NULL DEFAULT 0 CHECK (unit_price >= 0),
  setup_fee bigint NOT NULL DEFAULT 0 CHECK (setup_fee >= 0),
  is_active boolean NOT NULL DEFAULT true,
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE user_services (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  service_code text NOT NULL UNIQUE,
  customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
  product_id uuid REFERENCES products(id),
  service_name text NOT NULL,
  status service_status NOT NULL DEFAULT 'PENDING_ACTIVATION',
  billing_cycle billing_cycle NOT NULL DEFAULT 'MONTHLY',
  unit_price bigint NOT NULL DEFAULT 0,
  setup_fee bigint NOT NULL DEFAULT 0,
  activated_at timestamptz,
  suspended_at timestamptz,
  terminated_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX user_services_customer_idx ON user_services(customer_id);

CREATE TABLE customer_prices (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  customer_id uuid NOT NULL REFERENCES customers(id),
  product_id uuid NOT NULL REFERENCES products(id) ON DELETE CASCADE,
  unit_price bigint NOT NULL CHECK (unit_price >= 0),
  setup_fee bigint NOT NULL DEFAULT 0 CHECK (setup_fee >= 0),
  updated_by uuid REFERENCES users(id),
  updated_at timestamptz NOT NULL DEFAULT now(),
  UNIQUE (customer_id, product_id)
);

CREATE TABLE audit_logs (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  actor_id uuid,
  actor_email text,
  action text NOT NULL,
  entity_type text NOT NULL,
  entity_id uuid,
  details jsonb,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX audit_logs_created_idx ON audit_logs(created_at DESC);

-- ───────────── Invitations ─────────────
CREATE TABLE client_invitations (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  email text NOT NULL,
  customer_type customer_type NOT NULL,
  display_name text NOT NULL,
  token_hash text NOT NULL UNIQUE,
  invited_by uuid REFERENCES users(id),
  expires_at timestamptz NOT NULL DEFAULT now() + interval '14 days',
  accepted_at timestamptz,
  revoked_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX client_invitations_email_idx ON client_invitations(email);

-- ───────────── Network monitoring ─────────────
CREATE TABLE network_monitors (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  name text NOT NULL,
  location text,
  category text NOT NULL DEFAULT 'FACILITY' CHECK (category IN ('FACILITY','DEDICATED','TRANSIT')),
  kuma_monitor_id integer UNIQUE,
  status monitor_status NOT NULL DEFAULT 'PENDING',
  last_latency_ms double precision,
  last_checked_at timestamptz,
  is_active boolean NOT NULL DEFAULT true,
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE monitor_assignments (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  monitor_id uuid NOT NULL REFERENCES network_monitors(id) ON DELETE CASCADE,
  customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
  created_at timestamptz NOT NULL DEFAULT now(),
  UNIQUE (monitor_id, customer_id)
);

CREATE TABLE monitor_heartbeats (
  id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
  monitor_id uuid NOT NULL REFERENCES network_monitors(id) ON DELETE CASCADE,
  status monitor_status NOT NULL,
  latency_ms double precision,
  message text,
  checked_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX monitor_heartbeats_monitor_time_idx ON monitor_heartbeats(monitor_id, checked_at DESC);

-- ───────────── Announcements & notifications ─────────────
CREATE TABLE announcements (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  title text NOT NULL,
  body text NOT NULL,
  category announcement_category NOT NULL DEFAULT 'GENERAL',
  is_published boolean NOT NULL DEFAULT true,
  author_id uuid REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now()
);

CREATE TABLE notifications (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  user_id uuid NOT NULL REFERENCES users(id) ON DELETE CASCADE,
  title text NOT NULL,
  body text,
  link text,
  read_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX notifications_user_idx ON notifications(user_id, created_at DESC);

-- ───────────── Billing ─────────────
CREATE TABLE billing_doc_counters (
  doc_type billing_doc_type NOT NULL,
  customer_type customer_type NOT NULL,
  doc_year smallint NOT NULL,
  doc_month smallint NOT NULL,
  last_seq integer NOT NULL DEFAULT 0,
  PRIMARY KEY (doc_type, customer_type, doc_year, doc_month)
);

CREATE TABLE billing_documents (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  doc_type billing_doc_type NOT NULL,
  doc_number text UNIQUE,
  customer_id uuid NOT NULL REFERENCES customers(id),
  status billing_doc_status NOT NULL DEFAULT 'PENDING_APPROVAL',
  issue_date date NOT NULL DEFAULT current_date,
  due_date date,
  subtotal bigint NOT NULL DEFAULT 0,
  dpp bigint NOT NULL DEFAULT 0,
  vat bigint NOT NULL DEFAULT 0,
  stamp_duty bigint NOT NULL DEFAULT 0,
  total bigint NOT NULL DEFAULT 0,
  notes text,
  revision_note text,
  lifecycle_stage text,
  created_by uuid REFERENCES users(id),
  approved_by uuid REFERENCES users(id),
  approved_at timestamptz,
  paid_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX billing_documents_customer_idx ON billing_documents(customer_id, created_at DESC);
CREATE INDEX billing_documents_lifecycle_idx ON billing_documents(doc_type, status) WHERE due_date IS NOT NULL;

CREATE TABLE billing_items (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  document_id uuid NOT NULL REFERENCES billing_documents(id) ON DELETE CASCADE,
  description text NOT NULL,
  quantity numeric(12,2) NOT NULL DEFAULT 1 CHECK (quantity > 0),
  unit_price bigint NOT NULL DEFAULT 0 CHECK (unit_price >= 0),
  amount bigint NOT NULL DEFAULT 0,
  sort_order integer NOT NULL DEFAULT 0
);
CREATE INDEX billing_items_document_idx ON billing_items(document_id, sort_order);

CREATE TABLE billing_attachments (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  document_id uuid NOT NULL REFERENCES billing_documents(id) ON DELETE CASCADE,
  customer_id uuid NOT NULL REFERENCES customers(id),
  kind payment_kind NOT NULL,
  storage_path text NOT NULL,
  original_name text NOT NULL,
  mime_type text NOT NULL,
  file_size bigint NOT NULL,
  status legal_doc_status NOT NULL DEFAULT 'PENDING',
  uploaded_by uuid REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX billing_attachments_document_idx ON billing_attachments(document_id);

-- ───────────── Tickets ─────────────
CREATE TABLE ticket_counters (yr smallint PRIMARY KEY, last_seq integer NOT NULL DEFAULT 0);

CREATE TABLE tickets (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  ticket_no text UNIQUE,
  customer_id uuid NOT NULL REFERENCES customers(id),
  created_by uuid REFERENCES users(id),
  category ticket_category NOT NULL DEFAULT 'GENERAL',
  subject text NOT NULL,
  description text,
  details jsonb NOT NULL DEFAULT '{}'::jsonb,
  attachment_path text,
  attachment_mime text,
  status ticket_status NOT NULL DEFAULT 'OPEN',
  epass_code text,
  created_at timestamptz NOT NULL DEFAULT now(),
  updated_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX tickets_customer_idx ON tickets(customer_id, created_at DESC);
CREATE INDEX tickets_status_idx ON tickets(status);

CREATE TABLE ticket_messages (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  ticket_id uuid NOT NULL REFERENCES tickets(id) ON DELETE CASCADE,
  author_id uuid NOT NULL REFERENCES users(id),
  is_staff boolean NOT NULL DEFAULT false,
  body text NOT NULL,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX ticket_messages_ticket_idx ON ticket_messages(ticket_id, created_at);

-- ───────────── Pre-orders & contracts ─────────────
CREATE TABLE pre_orders (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
  product_id uuid NOT NULL REFERENCES products(id),
  quantity integer NOT NULL DEFAULT 1 CHECK (quantity BETWEEN 1 AND 1000),
  billing_cycle billing_cycle NOT NULL DEFAULT 'MONTHLY',
  notes text,
  status text NOT NULL DEFAULT 'PENDING_APPROVAL' CHECK (status IN ('PENDING_APPROVAL','APPROVED','REJECTED')),
  review_note text,
  quotation_id uuid REFERENCES billing_documents(id),
  created_by uuid NOT NULL REFERENCES users(id),
  reviewed_by uuid REFERENCES users(id),
  reviewed_at timestamptz,
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX pre_orders_customer_idx ON pre_orders(customer_id, created_at DESC);
CREATE INDEX pre_orders_status_idx ON pre_orders(status, created_at DESC);

CREATE TABLE contracts (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  customer_id uuid NOT NULL REFERENCES customers(id) ON DELETE CASCADE,
  title text NOT NULL,
  contract_type text NOT NULL DEFAULT 'MSA' CHECK (contract_type IN ('MSA','SLA','NDA','ADDENDUM','OTHER')),
  file_path text NOT NULL,
  mime_type text NOT NULL,
  start_date date,
  end_date date,
  uploaded_by uuid NOT NULL REFERENCES users(id),
  created_at timestamptz NOT NULL DEFAULT now(),
  CONSTRAINT contracts_dates CHECK (end_date IS NULL OR start_date IS NULL OR end_date >= start_date)
);
CREATE INDEX contracts_customer_idx ON contracts(customer_id);

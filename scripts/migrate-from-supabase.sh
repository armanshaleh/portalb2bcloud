#!/usr/bin/env bash
# Copies all data from the old Supabase/Lovable Cloud database into the new PostgreSQL schema.
#
#   OLD_DATABASE_URL=postgres://...supabase...  DATABASE_URL=postgres://postgres@localhost/portal \
#     ./scripts/migrate-from-supabase.sh
#
# Requirements
#  - psql 14+ on the machine running this script.
#  - The NEW database is freshly migrated (`wisecloud-portal migrate`) and still EMPTY.
#  - DATABASE_URL must connect as a PostgreSQL superuser for this one-off import: triggers
#    (numbering, notifications) are switched off with session_replication_role=replica so
#    existing numbers are preserved and no notifications are re-sent.
#  - Read access to the old database (auth + public schemas).
#
# Passwords: Supabase stores bcrypt hashes; the new portal accepts them and upgrades each one to
# Argon2id on the user's next sign-in, so nobody needs a password reset.
# Files: copy the `legal-documents` bucket into STORAGE_DIR keeping the same paths (see README).
set -euo pipefail

: "${OLD_DATABASE_URL:?set OLD_DATABASE_URL (old Supabase database)}"
: "${DATABASE_URL:?set DATABASE_URL (new database, superuser)}"

OLD=(psql "$OLD_DATABASE_URL" -X -q -v ON_ERROR_STOP=1)
NEW=(psql "$DATABASE_URL" -X -q -v ON_ERROR_STOP=1)

existing=$("${NEW[@]}" -tAc "SELECT count(*) FROM users")
if [ "$existing" != "0" ]; then
  echo "The new database already has $existing user(s). Run this only on an empty, freshly migrated database." >&2
  exit 1
fi

# copy <target table(columns)> <select on the old database>
copy() {
  local target="$1" query="$2"
  "${OLD[@]}" -c "\\copy ($query) TO STDOUT WITH (FORMAT csv)" |
    "${NEW[@]}" -c "SET session_replication_role = replica" -c "\\copy $target FROM STDIN WITH (FORMAT csv)"
  local table="${target%%(*}"
  printf '  %-24s %s rows\n' "$table" "$("${NEW[@]}" -tAc "SELECT count(*) FROM $table")"
}

echo "Copying data…"
# Login accounts: Supabase bans become disabled_at, except archived customers (archive alone blocks them).
copy "users(id,email,password_hash,full_name,disabled_at,last_sign_in_at,created_at)" "
  SELECT u.id, lower(u.email), NULLIF(u.encrypted_password, ''), COALESCE(u.raw_user_meta_data->>'full_name', ''),
         CASE WHEN u.banned_until > now() AND NOT EXISTS (SELECT 1 FROM public.customers c WHERE c.user_id = u.id AND c.archived_at IS NOT NULL)
              THEN now() END,
         u.last_sign_in_at, u.created_at
  FROM auth.users u WHERE u.email IS NOT NULL AND u.deleted_at IS NULL"
copy "user_roles(id,user_id,role)" "SELECT id, user_id, role FROM public.user_roles"
copy "customer_code_counters(code_year,code_type,last_seq)" "SELECT code_year, code_type, last_seq FROM public.customer_code_counters"
copy "customers(id,user_id,customer_code,customer_type,status,company_name,npwp_number,nib_number,kemenkumham_sk,director_name,director_ktp_number,full_name,ktp_number,verified_email,rejection_reason,verified_at,verified_by,archived_at,archived_by,created_at,updated_at)" "
  SELECT id, user_id, customer_code, customer_type, status, company_name, npwp_number, nib_number, kemenkumham_sk, director_name, director_ktp_number,
         full_name, ktp_number, lower(verified_email), rejection_reason, verified_at, verified_by, archived_at, archived_by, created_at, updated_at
  FROM public.customers"
copy "customer_contacts(id,customer_id,contact_type,name,email,phone,position,created_at)" "SELECT id, customer_id, contact_type, name, email, phone, position, created_at FROM public.customer_contacts"
copy "bank_accounts(id,customer_id,account_type,bank_name,account_number,account_name,is_primary,created_at)" "SELECT id, customer_id, account_type, bank_name, account_number, account_name, is_primary, created_at FROM public.bank_accounts"
copy "legal_documents(id,customer_id,doc_type,storage_path,original_name,mime_type,file_size,status,reviewed_by,reviewed_at,created_at)" "SELECT id, customer_id, doc_type, storage_path, original_name, mime_type, file_size, status, reviewed_by, reviewed_at, created_at FROM public.legal_documents"
copy "admin_notes(id,customer_id,author_id,author_email,note,created_at)" "SELECT id, customer_id, author_id, author_email, note, created_at FROM public.admin_notes"
copy "products(id,code,name,category,description,unit_price,setup_fee,is_active,created_at)" "SELECT id, code, name, category, description, round(unit_price)::bigint, round(setup_fee)::bigint, is_active, created_at FROM public.products"
copy "user_services(id,service_code,customer_id,product_id,service_name,status,billing_cycle,unit_price,setup_fee,activated_at,suspended_at,terminated_at,created_at)" "
  SELECT id, service_code, customer_id, product_id, service_name, status, billing_cycle, round(unit_price)::bigint, round(setup_fee)::bigint, activated_at, suspended_at, terminated_at, created_at FROM public.user_services"
copy "customer_prices(id,customer_id,product_id,unit_price,setup_fee,updated_by,updated_at)" "SELECT id, customer_id, product_id, round(unit_price)::bigint, round(setup_fee)::bigint, updated_by, updated_at FROM public.customer_prices"
copy "audit_logs(id,actor_id,actor_email,action,entity_type,entity_id,details,created_at)" "SELECT id, actor_id, actor_email, action, entity_type, entity_id, details, created_at FROM public.audit_logs"
copy "client_invitations(id,email,customer_type,display_name,token_hash,invited_by,expires_at,accepted_at,revoked_at,created_at)" "SELECT id, lower(email), customer_type, display_name, token_hash, invited_by, expires_at, accepted_at, revoked_at, created_at FROM public.client_invitations"
copy "network_monitors(id,name,location,category,kuma_monitor_id,status,last_latency_ms,last_checked_at,is_active,created_at)" "
  SELECT id, name, location, CASE WHEN category IN ('FACILITY','DEDICATED','TRANSIT') THEN category ELSE 'FACILITY' END, kuma_monitor_id, status, last_latency_ms::float8, last_checked_at, is_active, created_at FROM public.network_monitors"
copy "monitor_assignments(id,monitor_id,customer_id,created_at)" "SELECT id, monitor_id, customer_id, created_at FROM public.monitor_assignments"
copy "monitor_heartbeats(monitor_id,status,latency_ms,message,checked_at)" "SELECT monitor_id, status, latency_ms::float8, message, checked_at FROM public.monitor_heartbeats WHERE checked_at > now() - interval '30 days'"
copy "announcements(id,title,body,category,is_published,author_id,created_at)" "SELECT id, title, body, category, is_published, author_id, created_at FROM public.announcements"
copy "notifications(id,user_id,title,body,link,read_at,created_at)" "SELECT id, user_id, title, body, link, read_at, created_at FROM public.notifications"
copy "billing_doc_counters(doc_type,customer_type,doc_year,doc_month,last_seq)" "SELECT doc_type, customer_type, doc_year, doc_month, last_seq FROM public.billing_doc_counters"
copy "billing_documents(id,doc_type,doc_number,customer_id,status,issue_date,due_date,subtotal,dpp,vat,stamp_duty,total,notes,revision_note,lifecycle_stage,created_by,approved_by,approved_at,paid_at,created_at)" "
  SELECT id, doc_type, doc_number, customer_id, status, issue_date, due_date, round(subtotal)::bigint, round(dpp)::bigint, round(vat)::bigint, round(stamp_duty)::bigint, round(total)::bigint,
         notes, revision_note, lifecycle_stage, created_by, approved_by, approved_at, paid_at, created_at FROM public.billing_documents"
copy "billing_items(id,document_id,description,quantity,unit_price,amount,sort_order)" "SELECT id, document_id, description, round(quantity, 2), round(unit_price)::bigint, round(amount)::bigint, sort_order FROM public.billing_items"
copy "billing_attachments(id,document_id,customer_id,kind,storage_path,original_name,mime_type,file_size,status,uploaded_by,created_at)" "
  SELECT id, document_id, customer_id, kind, storage_path, original_name, mime_type, file_size, status, uploaded_by, created_at FROM public.billing_attachments"
copy "ticket_counters(yr,last_seq)" "SELECT yr, last_seq FROM public.ticket_counters"
copy "tickets(id,ticket_no,customer_id,created_by,category,subject,description,details,attachment_path,status,epass_code,created_at,updated_at)" "
  SELECT id, ticket_no, customer_id, created_by, category, subject, description, details, attachment_path, status, epass_code, created_at, updated_at FROM public.tickets"
copy "ticket_messages(id,ticket_id,author_id,is_staff,body,created_at)" "SELECT id, ticket_id, author_id, is_staff, body, created_at FROM public.ticket_messages"
copy "pre_orders(id,customer_id,product_id,quantity,billing_cycle,notes,status,review_note,quotation_id,created_by,reviewed_by,reviewed_at,created_at)" "
  SELECT id, customer_id, product_id, quantity, billing_cycle, notes, status, review_note, quotation_id, created_by, reviewed_by, reviewed_at, created_at FROM public.pre_orders"
copy "contracts(id,customer_id,title,contract_type,file_path,mime_type,start_date,end_date,uploaded_by,created_at)" "
  SELECT id, customer_id, title, contract_type, file_path, mime_type, start_date, end_date, uploaded_by, created_at FROM public.contracts"

echo "Finishing…"
"${NEW[@]}" <<'SQL'
-- Customers registered in the old app had no 'client' role row; add it for consistency.
INSERT INTO user_roles (user_id, role) SELECT user_id, 'client' FROM customers ON CONFLICT DO NOTHING;
-- Imported notifications are history: never email them.
UPDATE notifications SET emailed_at = created_at WHERE emailed_at IS NULL;
-- Active services are billed automatically from the next 1st of the month (adjust per service if needed).
UPDATE user_services SET next_invoice_date = (date_trunc('month', now()) + interval '1 month')::date, setup_billed = true
  WHERE status = 'ACTIVE' AND next_invoice_date IS NULL;
-- Counters must never fall behind the numbers that already exist.
INSERT INTO ticket_counters (yr, last_seq)
  SELECT substring(ticket_no from 5 for 4)::smallint, max(substring(ticket_no from 10)::int) FROM tickets WHERE ticket_no ~ '^TCK-\d{4}-\d+$' GROUP BY 1
  ON CONFLICT (yr) DO UPDATE SET last_seq = GREATEST(ticket_counters.last_seq, EXCLUDED.last_seq);
INSERT INTO service_counters (yr, last_seq)
  SELECT substring(service_code from 5 for 2)::smallint, max(substring(service_code from 8)::int) FROM user_services WHERE service_code ~ '^SVC-\d{2}-\d+$' GROUP BY 1
  ON CONFLICT (yr) DO UPDATE SET last_seq = GREATEST(service_counters.last_seq, EXCLUDED.last_seq);
ANALYZE;
SQL

echo "Integrity check (all should be 0):"
"${NEW[@]}" -c "
SELECT 'customers without login' AS check, count(*) FROM customers c WHERE NOT EXISTS (SELECT 1 FROM users u WHERE u.id = c.user_id)
UNION ALL SELECT 'roles without login', count(*) FROM user_roles r WHERE NOT EXISTS (SELECT 1 FROM users u WHERE u.id = r.user_id)
UNION ALL SELECT 'notifications without login', count(*) FROM notifications n WHERE NOT EXISTS (SELECT 1 FROM users u WHERE u.id = n.user_id)
UNION ALL SELECT 'ticket messages without author', count(*) FROM ticket_messages m WHERE NOT EXISTS (SELECT 1 FROM users u WHERE u.id = m.author_id)
UNION ALL SELECT 'items without document', count(*) FROM billing_items i WHERE NOT EXISTS (SELECT 1 FROM billing_documents d WHERE d.id = i.document_id)
UNION ALL SELECT 'accounts without password', count(*) FROM users WHERE password_hash IS NULL;"
echo
echo "Done. 'accounts without password' (e.g. the old passwordless bootstrap superuser) can sign in"
echo "after: wisecloud-portal create-superuser --email <email>   (or a staff password reset)."
echo "Next: copy the legal-documents bucket into STORAGE_DIR (see README), then start the portal."

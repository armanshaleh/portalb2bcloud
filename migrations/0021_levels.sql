-- Staff level + divisions. Level = authority (approvals, staff management); divisions = which menus a Manager or
-- Staff member uses. user_roles keeps derived rows so notifications can still be addressed by role.
ALTER TABLE users
  ADD COLUMN staff_level text CHECK (staff_level IN ('ADMINISTRATOR', 'CLEVEL', 'MANAGER', 'STAFF', 'INVESTOR')),
  ADD COLUMN divisions text[] NOT NULL DEFAULT '{}';

-- Existing accounts: Direktur → Administrator, CTO → C Level, Manager → Manager (Sales + NOC),
-- Admin → Staff (Finance + Legal), Teknisi → Staff (NOC); combined roles take the highest level and all divisions.
UPDATE users u SET
  staff_level = CASE
    WHEN EXISTS (SELECT 1 FROM user_roles r WHERE r.user_id = u.id AND r.role::text IN ('direktur', 'superuser')) THEN 'ADMINISTRATOR'
    WHEN EXISTS (SELECT 1 FROM user_roles r WHERE r.user_id = u.id AND r.role::text = 'cto') THEN 'CLEVEL'
    WHEN EXISTS (SELECT 1 FROM user_roles r WHERE r.user_id = u.id AND r.role::text IN ('manager', 'operator')) THEN 'MANAGER'
    ELSE 'STAFF' END,
  divisions = ARRAY(
    SELECT DISTINCT d FROM (
      SELECT unnest(CASE r.role::text WHEN 'manager' THEN ARRAY['SALES', 'NOC'] WHEN 'operator' THEN ARRAY['SALES', 'NOC']
                                      WHEN 'admin' THEN ARRAY['FINANCE', 'LEGAL'] WHEN 'teknisi' THEN ARRAY['NOC'] ELSE ARRAY[]::text[] END) AS d
      FROM user_roles r WHERE r.user_id = u.id) x ORDER BY d)
WHERE EXISTS (SELECT 1 FROM user_roles r WHERE r.user_id = u.id AND r.role::text IN ('direktur', 'superuser', 'cto', 'manager', 'operator', 'admin', 'teknisi'));
UPDATE users SET divisions = '{}' WHERE staff_level IN ('ADMINISTRATOR', 'CLEVEL', 'INVESTOR');

-- Derived roles for notifications.
DELETE FROM user_roles WHERE role::text <> 'client' AND user_id IN (SELECT id FROM users WHERE staff_level IS NOT NULL);
INSERT INTO user_roles (user_id, role)
SELECT u.id, x.role::app_role FROM users u CROSS JOIN LATERAL (
  SELECT 'direktur' AS role WHERE u.staff_level = 'ADMINISTRATOR'
  UNION SELECT 'cto' WHERE u.staff_level = 'CLEVEL'
  UNION SELECT 'investor' WHERE u.staff_level = 'INVESTOR'
  UNION SELECT 'manager' WHERE u.staff_level = 'MANAGER'
  UNION SELECT 'admin' WHERE u.staff_level IN ('MANAGER', 'STAFF') AND u.divisions && ARRAY['FINANCE', 'LEGAL']
  UNION SELECT 'teknisi' WHERE u.staff_level = 'STAFF' AND 'NOC' = ANY(u.divisions)
  UNION SELECT 'staff' WHERE u.staff_level = 'STAFF'
) x WHERE u.staff_level IS NOT NULL
ON CONFLICT DO NOTHING;

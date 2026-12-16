-- Staff levels replace company roles. New enum values first (they can only be used after this migration commits).
ALTER TYPE app_role ADD VALUE IF NOT EXISTS 'staff';
ALTER TYPE app_role ADD VALUE IF NOT EXISTS 'investor';

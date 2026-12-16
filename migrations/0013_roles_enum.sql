-- Stage 4a — company roles. New enum values must be committed before use, so data moves in 0014.
ALTER TYPE app_role ADD VALUE IF NOT EXISTS 'direktur';
ALTER TYPE app_role ADD VALUE IF NOT EXISTS 'cto';
ALTER TYPE app_role ADD VALUE IF NOT EXISTS 'manager';
ALTER TYPE app_role ADD VALUE IF NOT EXISTS 'teknisi';

-- English is the default language; Indonesian stays one click away (language switch).
-- Existing staff move to English; customers keep what they have.
ALTER TABLE users ALTER COLUMN language SET DEFAULT 'en';
UPDATE users SET language = 'en' WHERE language = 'id' AND staff_level IS NOT NULL;

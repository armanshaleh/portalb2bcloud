-- Customers move to English too (portal, emails and PDFs follow the account language).
UPDATE users SET language = 'en' WHERE language = 'id';

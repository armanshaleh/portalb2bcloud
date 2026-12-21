-- Template S&K penawaran tambahan per lini (selain 5 template bawaan di quote_terms),
-- dan pengikatan kategori produk ke template tambahan.
CREATE TABLE quote_term_templates (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  service_line service_line NOT NULL,
  name text NOT NULL CHECK (char_length(name) BETWEEN 2 AND 60),
  points text[] NOT NULL,
  updated_by uuid REFERENCES users(id) ON DELETE SET NULL,
  updated_at timestamptz NOT NULL DEFAULT now(),
  created_at timestamptz NOT NULL DEFAULT now()
);
CREATE UNIQUE INDEX quote_term_templates_line_name ON quote_term_templates (service_line, lower(name));

ALTER TABLE product_categories ADD COLUMN sk_template_id uuid REFERENCES quote_term_templates(id) ON DELETE SET NULL;

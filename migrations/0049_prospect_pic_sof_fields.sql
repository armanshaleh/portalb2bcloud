-- Nama PIC calon pelanggan, dicetak di "Kepada" penawaran.
ALTER TABLE prospects ADD COLUMN pic_name text NOT NULL DEFAULT '';

-- S&K yang sudah disimpan: angka mengikuti portal, tanpa kata "kemitraan".
CREATE FUNCTION pg_temp.sk_fix(a text[]) RETURNS text[] LANGUAGE sql AS $$
  SELECT array_agg(regexp_replace(replace(replace(replace(replace(x,
      '14 (empat belas) hari sejak tanggal terbit', '{masa_berlaku} hari sejak tanggal terbit'),
      'Harga bandwidth Partnership (kemitraan)', 'Harga Internet Partnership'),
      'kepada mitra (selanjutnya "Agen")', 'kepada Agen'),
      'SPK kemitraan', 'SPK Internet Partnership'),
    '([Jj]atuh tempo )(7|14|21) hari', '\1{jatuh_tempo} hari', 'g') ORDER BY i)
  FROM unnest(a) WITH ORDINALITY AS u(x, i)
$$;
UPDATE quote_terms SET points = pg_temp.sk_fix(points) WHERE cardinality(points) > 0;
UPDATE quote_term_templates SET points = pg_temp.sk_fix(points) WHERE cardinality(points) > 0;

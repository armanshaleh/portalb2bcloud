-- Teks notifikasi tanpa titik tengah: tulis ulang fungsi yang masih memakainya, lalu data yang sudah tersimpan.
DO $$
DECLARE f record;
BEGIN
  FOR f IN SELECT p.oid FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
           WHERE n.nspname = 'public' AND p.prokind = 'f' AND p.prosrc LIKE '%' || chr(183) || '%'
  LOOP
    EXECUTE replace(pg_get_functiondef(f.oid), ' ' || chr(183) || ' ', ' - ');
  END LOOP;
END $$;
UPDATE notifications SET title = replace(title, ' ' || chr(183) || ' ', ' - '), body = replace(body, ' ' || chr(183) || ' ', ' - ')
 WHERE title LIKE '%' || chr(183) || '%' OR body LIKE '%' || chr(183) || '%';
UPDATE products SET name = replace(name, ' ' || chr(183) || ' ', ' - ') WHERE code LIKE 'DMO-%' AND name LIKE '%' || chr(183) || '%';

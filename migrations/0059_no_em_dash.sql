-- Ganti tanda pisah panjang dengan tanda hubung pada fungsi notifikasi dan data yang sudah tersimpan.
DO $$
DECLARE f record;
BEGIN
  FOR f IN SELECT p.oid FROM pg_proc p JOIN pg_namespace n ON n.oid = p.pronamespace
           WHERE n.nspname = 'public' AND p.prokind = 'f' AND p.prosrc LIKE '%' || chr(8212) || '%'
  LOOP
    EXECUTE replace(pg_get_functiondef(f.oid), chr(8212), '-');
  END LOOP;
END $$;
UPDATE notifications SET title = replace(title, chr(8212), '-'), body = replace(body, chr(8212), '-')
 WHERE title LIKE '%' || chr(8212) || '%' OR body LIKE '%' || chr(8212) || '%';

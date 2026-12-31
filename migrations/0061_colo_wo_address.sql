-- Alamat WO Colocation mengikuti lokasi layanan produk.
UPDATE work_orders SET site_address = colo->>'location' WHERE is_colo AND COALESCE(colo->>'location', '') <> '';

-- Tidak ada kategori bawaan: hapus kategori dari migrasi 0009/0010 yang belum dipakai produk.
DELETE FROM product_categories
 WHERE name IN ('Colocation', 'Dedicated Server', 'Internet Fiber Optic', 'Bandwidth Internet', 'IP Transit', 'Content',
                'Penjualan Perangkat', 'Jasa Setup & Instalasi', 'Remote Hands', 'Managed Service')
   AND NOT EXISTS (SELECT 1 FROM products p WHERE p.category_id = product_categories.id);

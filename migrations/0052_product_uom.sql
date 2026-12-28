-- Satuan jumlah produk, dicetak di penawaran dan SOF: unit, rack, U, Mbps, Gbps, pcs, dan lainnya.
ALTER TABLE products ADD COLUMN IF NOT EXISTS uom text NOT NULL DEFAULT 'unit';

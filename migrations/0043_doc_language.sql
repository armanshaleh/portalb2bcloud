-- Bahasa PDF tagihan/penawaran/PO diatur per pelanggan dan per vendor (terpisah dari bahasa tampilan portal).
ALTER TABLE customers ADD COLUMN doc_language text NOT NULL DEFAULT 'id' CHECK (doc_language IN ('id','en'));
ALTER TABLE vendors ADD COLUMN doc_language text NOT NULL DEFAULT 'id' CHECK (doc_language IN ('id','en'));

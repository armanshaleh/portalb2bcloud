-- Work Order Colocation: data teknisi, data teknis per perangkat, login akses (terenkripsi) dan versi Terbit.
ALTER TABLE users
  ADD COLUMN employee_code text,
  ADD COLUMN phone text;

ALTER TABLE work_orders
  ADD COLUMN is_colo boolean NOT NULL DEFAULT false,
  ADD COLUMN job_type text,
  ADD COLUMN colo jsonb NOT NULL DEFAULT '{}'::jsonb,
  ADD COLUMN secrets jsonb NOT NULL DEFAULT '{}'::jsonb,
  ADD COLUMN lead_id uuid REFERENCES users(id) ON DELETE SET NULL,
  ADD COLUMN checked text[] NOT NULL DEFAULT '{}',
  ADD COLUMN device_seq integer NOT NULL DEFAULT 0,
  ADD COLUMN issued_pdf bytea;

-- Nomor urut perangkat tidak pernah dipakai ulang (work_orders.device_seq).
CREATE TABLE wo_devices (
  id uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  work_order_id uuid NOT NULL REFERENCES work_orders(id) ON DELETE CASCADE,
  no integer NOT NULL,
  data jsonb NOT NULL DEFAULT '{}'::jsonb,
  bmc_temp_enc text,
  bmc_pass_enc text,
  created_at timestamptz NOT NULL DEFAULT now(),
  UNIQUE (work_order_id, no)
);

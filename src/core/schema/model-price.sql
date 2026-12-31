-- FR-MDL-03. A price the user set for one model of one connection; what a provider lists is not kept.
-- Micro US dollars per million tokens. The top is MAX_PRICE_MICROS of price.ts.
CREATE TABLE model_prices (
  connection_id TEXT NOT NULL REFERENCES connections (id) ON DELETE CASCADE,
  -- The bytes too: length() of a text stops at its first NUL.
  upstream_model_id TEXT NOT NULL
    CHECK (length(upstream_model_id) BETWEEN 1 AND 256 AND length(CAST(upstream_model_id AS BLOB)) <= 1024),
  price_in_micros INTEGER NOT NULL CHECK (price_in_micros BETWEEN 0 AND 10000000000),
  price_out_micros INTEGER NOT NULL CHECK (price_out_micros BETWEEN 0 AND 10000000000),
  updated_at INTEGER NOT NULL,
  PRIMARY KEY (connection_id, upstream_model_id)
) STRICT;

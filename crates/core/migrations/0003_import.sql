CREATE TABLE raw_records (
  id INTEGER PRIMARY KEY, batch_id INTEGER NOT NULL REFERENCES import_batches(id), row_number INTEGER NOT NULL,
  fields TEXT NOT NULL CHECK (json_valid(fields)),                       -- [["name","text"],…], every original field in order
  outcome TEXT NOT NULL CHECK (outcome IN ('created','merged','review')),
  transaction_id INTEGER REFERENCES transactions(id) ON DELETE SET NULL,
  fingerprint TEXT, fingerprint_ordinal INTEGER CHECK (fingerprint_ordinal >= 0),   -- what the row was read as (task 2.7); NULL for outcome 'review'
  UNIQUE (batch_id, row_number),
  CHECK ((fingerprint IS NULL) = (fingerprint_ordinal IS NULL) AND (fingerprint IS NULL) = (outcome = 'review'))
) STRICT;
CREATE INDEX raw_records_by_transaction ON raw_records (transaction_id);
CREATE INDEX raw_records_by_fingerprint ON raw_records (fingerprint);
CREATE TABLE import_changes (
  id INTEGER PRIMARY KEY, batch_id INTEGER NOT NULL REFERENCES import_batches(id),
  transaction_id INTEGER NOT NULL REFERENCES transactions(id) ON DELETE CASCADE,
  field TEXT NOT NULL CHECK (field IN ('matched','status','posted_date','transaction_date','amount_minor','cleaned_description','source_kind','source_id',
                                       'fingerprint','fingerprint_ordinal','transfer_partner_id','splits','review','updated_at')),
  old_value TEXT                                                         -- the value before, as text; NULL when it was NULL
) STRICT;
CREATE INDEX import_changes_by_batch ON import_changes (batch_id);
CREATE TABLE review_items (
  id INTEGER PRIMARY KEY,
  kind TEXT NOT NULL CHECK (kind IN ('possible_duplicate','possible_transfer','unreadable_row','balance_mismatch','card_settlement')),
  transaction_id INTEGER REFERENCES transactions(id) ON DELETE CASCADE, candidate_id INTEGER REFERENCES transactions(id) ON DELETE SET NULL,
  batch_id INTEGER REFERENCES import_batches(id), raw_record_id INTEGER REFERENCES raw_records(id) ON DELETE CASCADE,
  reason TEXT NOT NULL, created_at TEXT NOT NULL, resolved_at TEXT,
  resolution TEXT CHECK (resolution IN ('merged','kept_both','linked','dismissed'))
) STRICT;
CREATE TABLE import_mappings (id INTEGER PRIMARY KEY, heading_fingerprint TEXT NOT NULL UNIQUE, profile_toml TEXT NOT NULL, created_at TEXT NOT NULL) STRICT;

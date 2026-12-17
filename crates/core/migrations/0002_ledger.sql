CREATE TABLE institutions (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, country TEXT NOT NULL CHECK (country IN ('US','FR')), created_at TEXT NOT NULL) STRICT;
CREATE TABLE accounts (
  id INTEGER PRIMARY KEY, institution_id INTEGER NOT NULL REFERENCES institutions(id), name TEXT NOT NULL UNIQUE,
  type TEXT NOT NULL CHECK (type IN ('checking','savings','card','cash','loan','investment','other')),
  currency TEXT NOT NULL CHECK (currency IN ('USD','EUR')), country TEXT NOT NULL CHECK (country IN ('US','FR')),
  number_last4 TEXT CHECK (number_last4 IS NULL OR length(number_last4) BETWEEN 1 AND 4),
  deferred_debit INTEGER NOT NULL DEFAULT 0 CHECK (deferred_debit IN (0,1)),
  settled_by_account_id INTEGER REFERENCES accounts(id),
  closed INTEGER NOT NULL DEFAULT 0 CHECK (closed IN (0,1)), created_at TEXT NOT NULL,
  CHECK ((deferred_debit = 1) = (settled_by_account_id IS NOT NULL))
) STRICT;
CREATE TABLE categories (
  id INTEGER PRIMARY KEY, parent_id INTEGER REFERENCES categories(id), name TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('income','expense','transfer','saving','debt')),
  essential INTEGER NOT NULL DEFAULT 0 CHECK (essential IN (0,1)),
  system_key TEXT UNIQUE CHECK (system_key IN ('uncategorised','transfer'))
) STRICT;
INSERT INTO categories (id, parent_id, name, kind, essential, system_key) VALUES
  (1, NULL, 'Uncategorised', 'expense', 0, 'uncategorised'), (2, NULL, 'Transfer', 'transfer', 0, 'transfer');
CREATE TABLE import_batches (
  id INTEGER PRIMARY KEY, account_id INTEGER NOT NULL REFERENCES accounts(id),
  file_sha256 TEXT NOT NULL CHECK (length(file_sha256) = 64), profile_id TEXT NOT NULL,
  rows_read INTEGER NOT NULL DEFAULT 0, rows_created INTEGER NOT NULL DEFAULT 0, rows_merged INTEGER NOT NULL DEFAULT 0, rows_review INTEGER NOT NULL DEFAULT 0,
  closing_balance_minor INTEGER, closing_balance_date TEXT, created_at TEXT NOT NULL, undone_at TEXT
) STRICT;
CREATE TABLE transactions (
  id INTEGER PRIMARY KEY, account_id INTEGER NOT NULL REFERENCES accounts(id),
  posted_date TEXT NOT NULL, transaction_date TEXT, amount_minor INTEGER NOT NULL,
  original_description TEXT NOT NULL, cleaned_description TEXT NOT NULL, payee_id INTEGER,
  status TEXT NOT NULL CHECK (status IN ('pending','posted')),
  source_kind TEXT NOT NULL CHECK (source_kind IN ('file','manual','connection')), source_id TEXT,
  fingerprint TEXT NOT NULL, fingerprint_ordinal INTEGER NOT NULL CHECK (fingerprint_ordinal >= 0),
  import_batch_id INTEGER REFERENCES import_batches(id), transfer_partner_id INTEGER REFERENCES transactions(id),
  created_at TEXT NOT NULL, updated_at TEXT NOT NULL
) STRICT;
CREATE UNIQUE INDEX transactions_fingerprint ON transactions (account_id, fingerprint, fingerprint_ordinal);
CREATE INDEX transactions_amount ON transactions (account_id, amount_minor, posted_date);
CREATE TABLE splits (
  id INTEGER PRIMARY KEY, transaction_id INTEGER NOT NULL REFERENCES transactions(id) ON DELETE CASCADE,
  category_id INTEGER NOT NULL REFERENCES categories(id), amount_minor INTEGER NOT NULL, item_id INTEGER, note TEXT
) STRICT;
CREATE INDEX splits_by_transaction ON splits (transaction_id);
CREATE TRIGGER transactions_original_description_fixed BEFORE UPDATE OF original_description ON transactions
  BEGIN SELECT RAISE(ABORT, 'ledger.original_description_fixed'); END;
CREATE TRIGGER splits_transaction_fixed BEFORE UPDATE OF transaction_id ON splits
  BEGIN SELECT RAISE(ABORT, 'ledger.split_transaction_fixed'); END;
CREATE TRIGGER splits_keep_one BEFORE DELETE ON splits
  WHEN (SELECT count(*) FROM splits WHERE transaction_id = OLD.transaction_id) = 1
   AND EXISTS (SELECT 1 FROM transactions WHERE id = OLD.transaction_id)
  BEGIN SELECT RAISE(ABORT, 'ledger.last_split'); END;

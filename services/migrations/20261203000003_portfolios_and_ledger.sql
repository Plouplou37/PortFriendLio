-- Portfolios and the append-only ledger (ADR-0009), with amounts sealed per user (ADR-0007).

CREATE TABLE portfolios (
    id                  uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    owner_id            uuid        NOT NULL REFERENCES users (id) ON DELETE RESTRICT,
    envelope            text        NOT NULL CHECK (envelope IN ('PEA', 'CTO')),
    name                text        NOT NULL CHECK (char_length(name) BETWEEN 1 AND 80),
    -- Performance starts here, and imported lines may not predate it (ADR-0021).
    tracking_started_on date        NOT NULL DEFAULT current_date,
    created_at          timestamptz NOT NULL DEFAULT now(),
    -- Target of composite foreign keys, so a row's owner always matches its portfolio's owner.
    CONSTRAINT portfolios_id_owner_unique UNIQUE (id, owner_id)
);

CREATE INDEX portfolios_owner_id_idx ON portfolios (owner_id);

-- Sharing is all or nothing (PRODUCT.md §6). The owner must be a member of the circle, and
-- leaving the circle withdraws the share automatically.
CREATE TABLE portfolio_shares (
    portfolio_id uuid        NOT NULL,
    circle_id    uuid        NOT NULL,
    owner_id     uuid        NOT NULL,
    shared_at    timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (portfolio_id, circle_id),
    CONSTRAINT portfolio_shares_portfolio_fk FOREIGN KEY (portfolio_id, owner_id)
        REFERENCES portfolios (id, owner_id) ON DELETE CASCADE,
    CONSTRAINT portfolio_shares_owner_is_member_fk FOREIGN KEY (circle_id, owner_id)
        REFERENCES circle_members (circle_id, user_id) ON DELETE CASCADE
);

CREATE INDEX portfolio_shares_circle_id_idx ON portfolio_shares (circle_id);

-- True when a value has the shape of a pfl_crypto sealed value (format 1): format byte, a
-- non-zero key version, nonce and tag. A plaintext amount such as '12.5' can never pass,
-- so an encrypted column can never hold a plaintext amount by mistake.
CREATE FUNCTION is_sealed_v1(value bytea) RETURNS boolean
    LANGUAGE sql IMMUTABLE STRICT PARALLEL SAFE
    RETURN octet_length(value) >= 30
        AND get_byte(value, 0) = 1
        AND get_byte(value, 1) > 0;

-- The financial history: one row per operation, only ever appended. Positions, weights
-- and performance are projections rebuilt from it. Amounts are sealed with the owner's
-- data key and bound to (owner, table, column, row); everything else is plain metadata
-- that circles may see.
CREATE TABLE ledger_entries (
    id                uuid        PRIMARY KEY DEFAULT gen_random_uuid(),
    portfolio_id      uuid        NOT NULL,
    owner_id          uuid        NOT NULL,
    entry_kind        text        NOT NULL CHECK (entry_kind IN (
        'buy', 'sell', 'deposit', 'withdrawal', 'dividend', 'split', 'correction'
    )),
    isin              text        CHECK (isin ~ '^[A-Z]{2}[A-Z0-9]{9}[0-9]$'),
    ticker            text        CHECK (ticker ~ '^[A-Z0-9.-]{1,12}$'),
    currency          text        NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    -- Version of the owner's data key that sealed the *_enc columns (also in each header).
    key_version       smallint    NOT NULL CHECK (key_version BETWEEN 1 AND 255),
    quantity_enc      bytea       CHECK (is_sealed_v1(quantity_enc)),
    price_enc         bytea       CHECK (is_sealed_v1(price_enc)),
    fees_enc          bytea       CHECK (is_sealed_v1(fees_enc)),
    cash_amount_enc   bytea       CHECK (is_sealed_v1(cash_amount_enc)),
    occurred_at       timestamptz NOT NULL,
    logged_at         timestamptz NOT NULL DEFAULT now(),
    source            text        NOT NULL CHECK (source IN (
        'manual', 'screenshot', 'file', 'broker_email', 'broker_api', 'aggregator'
    )),
    -- A correction is a new entry that supersedes an earlier one; it carries the corrected
    -- values. The original stays, so the edit history is visible.
    corrects_entry_id uuid,
    CONSTRAINT ledger_entries_id_portfolio_unique UNIQUE (id, portfolio_id),
    CONSTRAINT ledger_entries_portfolio_fk FOREIGN KEY (portfolio_id, owner_id)
        REFERENCES portfolios (id, owner_id) ON DELETE RESTRICT,
    CONSTRAINT ledger_entries_correction_same_portfolio_fk FOREIGN KEY (corrects_entry_id, portfolio_id)
        REFERENCES ledger_entries (id, portfolio_id) ON DELETE RESTRICT,
    CONSTRAINT ledger_entries_correction_link
        CHECK ((entry_kind = 'correction') = (corrects_entry_id IS NOT NULL)),
    CONSTRAINT ledger_entries_trade_fields CHECK (
        entry_kind NOT IN ('buy', 'sell')
        OR (isin IS NOT NULL AND quantity_enc IS NOT NULL AND price_enc IS NOT NULL)
    ),
    CONSTRAINT ledger_entries_cash_fields CHECK (
        entry_kind NOT IN ('deposit', 'withdrawal', 'dividend') OR cash_amount_enc IS NOT NULL
    ),
    CONSTRAINT ledger_entries_instrument_fields CHECK (
        entry_kind NOT IN ('dividend', 'split') OR isin IS NOT NULL
    ),
    -- Backdating is allowed (with a "logged late" badge); logging the future is not.
    CONSTRAINT ledger_entries_not_in_future CHECK (occurred_at <= logged_at)
);

-- Each entry is corrected at most once; a later fix corrects the correction. The edit
-- history of an entry is therefore a simple chain.
CREATE UNIQUE INDEX ledger_entries_corrects_entry_id_unique
    ON ledger_entries (corrects_entry_id) WHERE corrects_entry_id IS NOT NULL;

-- Replaying a portfolio's history in order is how every projection is built.
CREATE INDEX ledger_entries_portfolio_timeline_idx
    ON ledger_entries (portfolio_id, occurred_at, logged_at);

COMMENT ON TABLE ledger_entries IS
    'Append-only operations log (ADR-0009). *_enc columns are sealed per user (ADR-0007).';

-- History is never rewritten: UPDATE, DELETE and TRUNCATE are refused, whatever the caller.
-- Errors use the project-specific SQLSTATE PF001 so the application can recognise them.
-- Erasing a deleted account's metadata is a deliberate procedure that arrives with
-- account deletion; until then, crypto-shredding (deleting user_keys rows) already makes
-- the amounts unreadable.
CREATE FUNCTION reject_ledger_mutation() RETURNS trigger
    LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'ledger_entries is append-only: % is not allowed', TG_OP
        USING ERRCODE = 'PF001',
              HINT = 'Append a correction entry that references the entry instead.';
END;
$$;

CREATE TRIGGER ledger_entries_append_only
    BEFORE UPDATE OR DELETE ON ledger_entries
    FOR EACH ROW EXECUTE FUNCTION reject_ledger_mutation();

CREATE TRIGGER ledger_entries_no_truncate
    BEFORE TRUNCATE ON ledger_entries
    FOR EACH STATEMENT EXECUTE FUNCTION reject_ledger_mutation();

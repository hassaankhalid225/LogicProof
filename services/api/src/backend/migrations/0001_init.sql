-- LogicProof lp-server PostgreSQL store, schema version 1 (ADR-0007, ADR-0010, ADR-0044).
-- Forward-only: a released migration is never edited (its SHA-256 is recorded and checked at
-- every start); changes come as new numbered files.
--
-- Documents are the canonical serde JSON of the lp-server state types, kept as text (not jsonb:
-- jsonb would refuse "\u0000" escapes and re-order keys). The columns next to them are indexes
-- for operators and reports; the documents are the truth, sealed by the server key.

-- The state counters, the generation (bumped by every commit; other server processes re-read
-- the state when it changed) and the signed seal over the state as `state.json` bytes.
CREATE TABLE lp_meta (
    id smallint PRIMARY KEY CHECK (id = 1),
    state_schema text NOT NULL,
    generation bigint NOT NULL CHECK (generation > 0),
    next_project bigint NOT NULL CHECK (next_project >= 0),
    next_analysis bigint NOT NULL CHECK (next_analysis >= 0),
    next_notification bigint NOT NULL CHECK (next_notification >= 0),
    next_release bigint NOT NULL CHECK (next_release >= 0),
    state_sha256 text NOT NULL CHECK (state_sha256 ~ '^[0-9a-f]{64}$'),
    seal bytea NOT NULL
);

-- Identity register (names live only here, never in the audit chain; ADR-0010 decision 8).
CREATE TABLE lp_users (
    id text PRIMARY KEY,
    username_key text NOT NULL,
    sso_issuer text,
    sso_subject text,
    doc text NOT NULL,
    CONSTRAINT lp_users_username_key UNIQUE (username_key) DEFERRABLE INITIALLY DEFERRED,
    CONSTRAINT lp_users_sso UNIQUE (sso_issuer, sso_subject) DEFERRABLE INITIALLY DEFERRED
);

CREATE TABLE lp_projects (
    id text PRIMARY KEY,
    doc text NOT NULL
);

CREATE TABLE lp_analyses (
    id text PRIMARY KEY,
    project_id text NOT NULL,
    status text NOT NULL,
    result_sha256 text NOT NULL,
    doc text NOT NULL
);
CREATE INDEX lp_analyses_project ON lp_analyses (project_id);

-- In-app notifications per person (a JSON array, oldest first).
CREATE TABLE lp_notifications (
    id text PRIMARY KEY,
    doc text NOT NULL
);

CREATE TABLE lp_releases (
    id text PRIMARY KEY,
    project_id text NOT NULL,
    pack_sha256 text NOT NULL,
    doc text NOT NULL
);

-- Serial assignment events per project (a JSON array, in order; FR-064).
CREATE TABLE lp_serials (
    id text PRIMARY KEY,
    doc text NOT NULL
);

-- Recorded tests per analysis.
CREATE TABLE lp_tests (
    id text PRIMARY KEY,
    doc text NOT NULL
);

CREATE TABLE lp_sso_requests (
    id text PRIMARY KEY,
    doc text NOT NULL
);

-- The hash-chained audit log (ADR-0010): `line` is the entry exactly as a line of `audit.log`
-- (canonical JSON, without the line end), so the chain and its checkpoints verify identically
-- in both stores. The other columns are copies for queries.
CREATE TABLE lp_audit_log (
    seq bigint PRIMARY KEY CHECK (seq >= 0),
    entry_hash text NOT NULL UNIQUE,
    prev_hash text NOT NULL,
    ts text NOT NULL,
    actor_id text NOT NULL,
    action text NOT NULL,
    object_type text NOT NULL,
    object_id text NOT NULL,
    object_hash text NOT NULL,
    line text NOT NULL
);
CREATE INDEX lp_audit_log_action ON lp_audit_log (action);
CREATE INDEX lp_audit_log_object ON lp_audit_log (object_type, object_id);

-- Append-only at the database level (ADR-0010 decision 3): nobody may change or remove an
-- entry, whatever their table privileges. Only the table owner can drop the trigger, and the
-- server's own role should not be the owner (operator guide).
CREATE FUNCTION lp_audit_log_append_only() RETURNS trigger
LANGUAGE plpgsql AS $$
BEGIN
    RAISE EXCEPTION 'lp_audit_log is append-only: % refused (ADR-0010, ADR-0044)', TG_OP
        USING ERRCODE = 'insufficient_privilege';
END;
$$;

CREATE TRIGGER lp_audit_log_no_update_delete
    BEFORE UPDATE OR DELETE ON lp_audit_log
    FOR EACH ROW EXECUTE FUNCTION lp_audit_log_append_only();

CREATE TRIGGER lp_audit_log_no_truncate
    BEFORE TRUNCATE ON lp_audit_log
    FOR EACH STATEMENT EXECUTE FUNCTION lp_audit_log_append_only();

REVOKE ALL ON lp_audit_log FROM PUBLIC;

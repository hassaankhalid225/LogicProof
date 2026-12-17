-- LogicProof lp-server PostgreSQL store, migration 2 (ADR-0051, ADR-0044 follow-up F-3).
--
-- Sign-in sessions, the failed-login lockout and the status of analysis jobs, shared by every
-- server process of this database (the file store keeps them in memory). They are not part of
-- the sealed state and not audited: the same per-request bookkeeping as before, now visible
-- to every process. Changed only inside a critical section (the state advisory lock), like
-- the state; `lp_runtime.generation` tells a process when another one changed them.

CREATE TABLE lp_runtime (
    id smallint PRIMARY KEY CHECK (id = 1),
    generation bigint NOT NULL
);
INSERT INTO lp_runtime (id, generation) VALUES (1, 0);

-- One row per session, keyed by the SHA-256 of the cookie token: the table never holds a
-- usable token (lp-auth `session_key`).
CREATE TABLE lp_sessions (
    key text PRIMARY KEY,
    actor_id text NOT NULL,
    doc text NOT NULL
);
CREATE INDEX lp_sessions_actor ON lp_sessions (actor_id);

-- One row per user name (lower case, as typed at the sign-in, known or not).
CREATE TABLE lp_lockout (
    name text PRIMARY KEY,
    doc text NOT NULL
);

-- One row per analysis job; `owner` is the instance id of the process that runs it.
CREATE TABLE lp_jobs (
    id text PRIMARY KEY,
    owner text NOT NULL,
    doc text NOT NULL
);

-- Schema for the jalan_sehat undian manager (home Postgres).
--
-- Notes on type choices:
--   * ids are BIGINT identity; core uses u64 newtypes, mapped via i64.
--   * date / drawn_at are TEXT holding ISO-8601 strings, matching core's
--     string-based, clock-free model (no time-crate dependency leaks in).
--   * ticket uniqueness is enforced on (event_id, number_norm) so the same
--     card can't be entered twice regardless of leading-zero/case spelling.

CREATE TABLE IF NOT EXISTS events (
    id     BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name   TEXT    NOT NULL,
    date   TEXT    NOT NULL,
    active BOOLEAN NOT NULL DEFAULT FALSE
);

CREATE TABLE IF NOT EXISTS holders (
    id   BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    name TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS tickets (
    id          BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    event_id    BIGINT NOT NULL REFERENCES events(id)  ON DELETE CASCADE,
    holder_id   BIGINT NOT NULL REFERENCES holders(id) ON DELETE RESTRICT,
    number_raw  TEXT   NOT NULL,
    number_norm TEXT   NOT NULL,
    UNIQUE (event_id, number_norm)
);

CREATE INDEX IF NOT EXISTS tickets_event_norm_idx
    ON tickets (event_id, number_norm);

CREATE TABLE IF NOT EXISTS wins (
    id        BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    event_id  BIGINT  NOT NULL REFERENCES events(id)  ON DELETE CASCADE,
    ticket_id BIGINT  NOT NULL REFERENCES tickets(id) ON DELETE CASCADE,
    prize     TEXT    NOT NULL,
    claimed   BOOLEAN NOT NULL DEFAULT FALSE,
    drawn_at  TEXT    NOT NULL,
    -- one win per ticket keeps "already won" unambiguous
    UNIQUE (ticket_id)
);

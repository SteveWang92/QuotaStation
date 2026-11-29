-- What happened to the computer's clock: the system clock moving against the monotonic one,
-- a check against internet time, the system clock coming back, or the user accepting its
-- new time. `occurred_at` is the trusted time; `system_ahead_ms` is how far the system clock
-- then sat ahead of it. Between a `moved` row and the next row that settles it, nothing
-- timestamped is recorded.
CREATE TABLE clock_events (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL,
    occurred_at TEXT NOT NULL,
    system_ahead_ms INTEGER NOT NULL
);

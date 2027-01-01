-- Migration 0007 — Plan studio recurring tasks (Stage A).
-- A task may carry a repeat rule: frequency (daily | weekly | monthly),
-- interval in periods (1..=365), and an optional last date on which an
-- occurrence may fall. NULL frequency means the task does not repeat.

ALTER TABLE task ADD COLUMN recurrence_freq TEXT;
ALTER TABLE task ADD COLUMN recurrence_interval INTEGER NOT NULL DEFAULT 1;
ALTER TABLE task ADD COLUMN recurrence_until INTEGER;

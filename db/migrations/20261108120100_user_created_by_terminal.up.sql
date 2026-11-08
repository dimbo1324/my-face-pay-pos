-- Which terminal created a user through the terminal API. A terminal may add templates to,
-- or erase, only users it created itself; users created by the bank channel (or before this
-- column existed) have no creating terminal and cannot be changed from any terminal.

ALTER TABLE users ADD COLUMN created_by_terminal uuid REFERENCES terminals (id);

CREATE INDEX users_created_by_terminal_idx ON users (created_by_terminal)
    WHERE created_by_terminal IS NOT NULL;

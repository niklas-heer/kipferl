"""Create time.db for the runs that need existing entries."""
import sqlite3

con = sqlite3.connect("time.db")
con.executescript("""
CREATE TABLE projects (id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE);
CREATE TABLE entries (id INTEGER PRIMARY KEY, project_id INTEGER NOT NULL REFERENCES projects(id) ON DELETE CASCADE, start TEXT NOT NULL, stop TEXT, note TEXT NOT NULL DEFAULT '');
INSERT INTO projects VALUES (1, 'Website'), (2, 'Garden');
INSERT INTO entries VALUES (1, 1, '2024-03-01T09:00:00', '2024-03-01T11:30:00', 'layout'), (2, 2, '2024-03-01T14:00:00', '2024-03-01T14:20:00', ''), (3, 1, '2024-03-02T08:15:00', NULL, 'fix, then test');
""")
con.close()

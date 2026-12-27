-- What the client calls a session and the folder it ran in, by its last name only. Both come
-- from the client's own files, so a session whose log was gone before they were recorded
-- keeps NULL, and one whose log goes afterwards keeps its name.
ALTER TABLE session_costs ADD COLUMN title TEXT;
ALTER TABLE session_costs ADD COLUMN project TEXT;

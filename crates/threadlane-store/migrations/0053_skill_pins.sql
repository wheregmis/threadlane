CREATE TABLE skill_pins (
    repository TEXT NOT NULL COLLATE NOCASE,
    path TEXT NOT NULL,
    review TEXT NOT NULL UNIQUE,
    summary TEXT NOT NULL,
    bundle TEXT NOT NULL,
    PRIMARY KEY (repository, path)
);

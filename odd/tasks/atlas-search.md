# ATLAS — Local search (FTS5)

Fifth deliverable: find anything you ever dropped into ATLAS — captures, day
notes and goals — from one search box, with no network and no embeddings yet.

## Specs

- **S1 — One search box.** Given a query, ATLAS returns the matching captures,
  day notes and goals, newest/most relevant first, each with what it is and
  where it came from. Quote: "quiero un tipo rag asi la ia tambien pueda acceder
  a lo necesario para saver que pasa".
- **S2 — Free, offline, built into SQLite.** Captures are searched with SQLite
  FTS5 (bundled with the database, no extra dependency, no model, no key).
  Quote: "quiero primero que sea gratis".
- **S3 — Malformed input never crashes the search.** A query of only symbols
  returns no results; FTS operators and quotes typed by the user are stripped
  instead of reaching MATCH and raising an error.
- **S4 — Accent and case insensitive.** "medico" finds "médico"; "CafÉ" finds
  "café". Quote: "que sea familiar para la persona que lo usa".

## Tasks

- T13 — `atlas-core`: `sanitize_query` + `text_matches` with tests. Specs: S3,
  S4.
- T14 — `atlas-server`: `captures_fts` virtual table kept in sync by triggers,
  `GET /api/search?q=` returning unified hits (captura, nota, meta). Specs: S1,
  S2, S3.
- T15 — `apps/web`: search input and results list on the plan screen. Specs:
  S1.

## Log

- L25: "sigue" (continue; next agreed step is the FTS5 search).
- L26 (evidence): bundled SQLite FTS5 verified with an in-memory test before
  implementation (`cargo test -p atlas-server` 3/3, including
  `tokenize='unicode61 remove_diacritics 2'`). T13 RED observed
  (`tests/search.rs` failed to compile before the `search` module existed),
  then `cargo test -p atlas-core` 41/41 (5 search + 9 capture + 9 day + 8
  interview + 10 markdown); `npm run typecheck` ok.

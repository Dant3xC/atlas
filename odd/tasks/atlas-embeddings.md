# ATLAS — Local semantic search (embeddings)

Sixth deliverable: search that understands meaning, not just words — "plata"
should find "gasté", "cansado" should find "sin energía" — running locally on
the user's machine with no API key.

## Specs

- **S1 — Semantic search works locally.** A query returns stored texts ranked by
  meaning similarity, computed in Rust on the user's machine. No cloud call, no
  account, no key at query time. Quote: "quiero un tipo rag asi la ia tambien
  pueda acceder a lo necesario para saver que pasa".
- **S2 — Deterministic ranking, testable without a model.** Cosine similarity
  and top-k ordering live in `atlas-core` as pure functions covered by tests, so
  the ranking logic is verified independently of the embedding model.
- **S3 — Keyword search keeps working.** Existing `/api/search?q=` behaviour
  (FTS5 + accent-insensitive) is preserved; semantic results are additive and
  labelled by source. Quote: "quiero primero que sea gratis".
- **S4 — Degrades honestly.** If the model cannot be loaded or downloaded, the
  app still searches by keyword and says so; it never silently returns nothing
  or pretends semantic search ran.

## Tasks

- T16 — Bounded feasibility probe of a local embedding dependency (build + one
  embedding). Report the result before building on it. Specs: S1, S4.
- T17 — `atlas-core`: `cosine`, `top_k` and a `Doc` type, with tests. Specs: S2.
- T18 — `atlas-server`: embed index table, rebuild endpoint, semantic mode in
  `/api/search`, honest degradation. Specs: S1, S3, S4.
- T19 — `apps/web`: show semantic results in the existing search panel. Specs:
  S1, S3.

## Log

- L26: "continua" (continue with the next agreed step: local embeddings).
- L27 (evidence): worker RED/GREEN on both crates; `cargo test -p atlas-core`
  45/45, `cargo test -p atlas-server` 7/7 (1 network probe ignored).
- L28 (defect found running it for real): with `MultilingualE5Small` every
  score sat between 0.79 and 0.83 and the ranking was noise — "plata" ranked
  "Una app para organizar la heladera" above "Gasté 15000 en comida". The DTO
  also dropped the score, so the quality could not be seen at all. Fixed: the
  hit now carries `score`, and the model is `ParaphraseMLMiniLML12V2`.
- L29 (evidence after fix): scores spread 0.075-0.348; keyword `plata` returns
  `[]` while `?mode=semantic&q=plata` returns `Gasté 15000 en comida` (0.302)
  first. `cansado` returns the médico reminder first, `comida` keeps the
  keyword hit on top.
- L27 (evidence): T16 probe succeeded: added `fastembed 9` (onnx CPU,
  `ort-download-binaries-native-tls`, `hf-hub-rustls-tls`, `MultilingualE5Small`),
  built on Windows, and embedded a Spanish sentence in a test (1 fresh temp cache,
  37.6s including download). T17 RED observed (`tests/semantic.rs` failed to
  compile before the `semantic` module existed), then `cargo test -p atlas-core`
  passed 45/45 (4 semantic + existing). T18/T19 implemented: embedding index
  table, `POST /api/search/rebuild`, `mode=semantic` additive and labelled hits,
  honest degradation message when the model or index is unavailable, and search
  panel UI showing semantic/keyword labels and rebuild notice. Verification:
  `cargo test -p atlas-core` 45/45; `cargo test -p atlas-server` 7/7 passed (1
  network probe test ignored).

# ATLAS — Real local datasets (nutrition and exercise)

Eleventh deliverable: replace the minimal placeholder tables with real, packaged,
offline datasets so the nutrition and exercise tools give true values without
touching the internet.

## Specs

- **S1 — Real data, packaged locally.** A fetch step downloads a public dataset,
  normalizes it and writes a local SQLite file the server reads. After that,
  lookups are offline. Quote: "que tenga, digamos, por ejemplo, un API de
  ejercicio, de nutrición. Así no tenga que buscar en internet".
- **S2 — Spanish queries work.** The user types "arroz", "pollo", "correr",
  "sentadillas": a small synonym table maps Spanish everyday terms to the
  dataset's entries. Quote: "que sea familiar para la persona que lo usa".
- **S3 — Provenance is honest.** Each packaged dataset records its source and
  licence in the built file; the answer cites the source. When the dataset is
  not installed the tool says so and falls back to the minimal table instead of
  inventing values. Quote: "que no necesita buscar en internet".
- **S4 — Free and offline at query time.** Public-domain or open-licence
  sources only; no key, no account, no network during lookups. Quote: "quiero
  primero que sea gratis".
- **S5 — Bounded size.** The packaged files stay small (tens of MB at most) so
  the app remains installable on a phone.

## Tasks

- T32 — Probe dataset availability (time-boxed): USDA FoodData Central CSV
  (public domain) and free-exercise-db JSON (public domain) or wger. Report
  what was actually downloadable and its size before building on it.
- T33 — `crates/atlas-datasets`: fetch + normalize + write SQLite, with a
  Spanish synonym table and recorded provenance; tests over a tiny fixture.
  Specs: S1, S2, S3, S5.
- T34 — `atlas-server`: nutrition and exercise tools query the packaged dataset
  when present, cite the source, and degrade to the minimal table with the
  existing honest message when absent. Specs: S1, S3, S4.
- T35 — `apps/web`: show the dataset status (installed with source, or not
  installed) in the tool menu. Specs: S3.

## Log

- L39: "dale continua" (continue with the agreed next step: real datasets).
- L40: T32–T35 done. T32 probe: USDA FoodData Central Foundation CSV downloaded from
  https://fdc.nal.usda.gov/fdc-datasets/FoodData_Central_foundation_food_csv_2025-04-24.zip
  (3,424,407 bytes zip, public domain / CC0 1.0); free-exercise-db downloaded from
  https://raw.githubusercontent.com/yuhonas/free-exercise-db/main/dist/exercises.json
  (1,026,280 bytes, public domain / Unlicense). Built packages:
  data/datasets/nutrition.sqlite (303 foods, 56 KB) and data/datasets/exercise.sqlite
  (897 exercises, 112 KB), each storing source, licence and Spanish synonyms.
  Note: `/data` is in .gitignore, so packaged files exist locally but are untracked.

# ATLAS — Tu día de hoy vivo

Third deliverable: "Tu día de hoy" stops being a read-only list and becomes a
day the user actually lives — mark the three priorities, register how the day
went, and see a streak build.

## Specs

- **S1 — Today is checkable.** The three priorities from the plan are tappable:
  each one can be marked done and unmarked. Progress is visible
  (`2/3`). Quote (chosen next step): "convertir 'Tu día de hoy' en pantalla
  viva — marcar las tres prioridades y registrar cómo te fue, para que ATLAS
  empiece a tener datos tuyos reales."
- **S2 — The day can be closed with a reading.** A 1–10 "¿cómo te fue?" value
  and an optional free-text note. Values outside 1–10 are rejected and leave
  the stored day unchanged.
- **S3 — Streak from real data.** The streak counts consecutive days (by
  calendar date) where at least one priority was completed. Insertion order
  must not matter and a gap breaks it. Quote: "que me sirva para llevar todo de
  mi dia a dia progreso".
- **S4 — Free and local.** No model, no network, no key: the day lives in the
  same local SQLite file. Quote: "quiero primero que sea gratis".

## Tasks

- T7 — `atlas-core`: `DayEntry` + `DayError` + `streak()`; tests already exist
  in `crates/atlas-core/tests/day.rs` and must pass unchanged. Specs: S1, S2,
  S3. Commit `c8c20c1`.
- T8 — `atlas-server`: `days` table, `/api/today` plus toggle, mood and note
  endpoints; the day is created from the current plan when first requested.
  Specs: S1, S2, S4. Commit `c8c20c1`.
- T9 — `apps/web`: tappable priorities with progress, the 1–10 reading, the
  note field, and the streak shown in "Tu evolución". Specs: S1, S2, S3.
  Commit `c8c20c1`.

## Log

- L20: "dale sigue con eso" (continue with "Tu día de hoy" as a live screen).
- L21 (evidence): worker RED observed (day tests failed to compile), then
  `cargo test -p atlas-core` 26/26; `cargo check -p atlas-server` ok; `npm run
  typecheck` ok. Parent rebuilt server + web and walked the live app: `/api/today`
  seeded three priorities from the plan, toggle returned `done_count` 1 and
  streak 1, an unknown index returned 400, mood 8 closed the day; in the browser
  the panel showed `2/3`, struck-through items and the streak reading as a
  fourth column in "Tu evolución".

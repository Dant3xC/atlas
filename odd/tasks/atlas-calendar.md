# ATLAS — Calendar as the spine

Eighth deliverable: a month calendar that holds everything together — each day
of your life with its state, and the dated things you capture sitting on the
day they belong to.

## Specs

- **S1 — The month is the spine.** A month grid where every day shows whether
  it has activity: how many priorities were completed, whether the day was
  closed with a reading, and whether anything is due that day. Quote: "debe
  haber calendario para apoyar todo".
- **S2 — A day opens.** Tapping a day shows its priorities, its reading and its
  note, so the calendar is a way in, not a dead end.
- **S3 — Captures carry a date when they say one.** "mañana tengo dentista",
  "pasado mañana", "el lunes", "el 5 de enero", "5/1" resolve to a real due
  date relative to a reference day. Captures with a date appear on that day in
  the grid. Quote: "que ayude a definir todo desde el celu".
- **S4 — Free, offline, deterministic.** Date resolution is plain Rust with an
  explicit reference day, so it is testable without a clock. No model, no key.
  Quote: "quiero primero que sea gratis".
- **S5 — The calendar does not lie.** A day without data is simply empty; a
  capture whose date cannot be resolved keeps no date instead of guessing.

## Tasks

- T23 — `atlas-core`: `when` module — resolve Spanish relative and absolute
  dates against a reference day, with tests. Specs: S3, S4, S5. Commit see below.
- T24 — `atlas-server`: `due_date` on captures, resolve it on capture creation,
  `GET /api/calendar?month=YYYY-MM` returning the per-day rollup. Specs: S1, S3.
- T25 — `apps/web`: month grid with day states, day detail, due items marked.
  Specs: S1, S2, S3.

## Log

- L31: "debe haber calendario para apoyar todo".

- L32 (evidence): worker RED observed on both crates; `cargo test -p atlas-core`
  67/67 (9 when tests), `cargo test -p atlas-server` 11/11 (1 ignored probe),
  `tsc --noEmit` and `vite build` ok.
- L33 (evidence, live): "mañana tengo dentista a las 10" resolved to 2027-01-02,
  "el 5 de enero empiezo el curso" to 2027-01-05, "el lunes tengo que ir al
  banco" to 2027-01-04 as Tarea; `GET /api/calendar?month=2027-01` returned
  per-day rollups with `due` items; the browser grid showed "Enero 2027" with
  the due marker on day 2 and the day detail "2 de enero".
- L34 (defect found live): a dated capture that was not money stayed classified
  as `Idea` ("mañana tengo dentista" -> Idea). Fixed in `create_capture`: a
  dated non-money capture is a `Recordatorio`; pinned by the server test.

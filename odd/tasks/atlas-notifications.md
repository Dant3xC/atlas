# ATLAS — Reminders that actually reach you

Ninth deliverable: a dated capture should not sit in the database waiting to be
found — ATLAS must tell you about it, without any push service or paid worker.

## Specs

- **S1 — Today's dues are always visible.** Opening ATLAS shows the dated items
  that are due today (and overdue), in the app, from stored data. This works on
  every browser, installed or not. Quote: "Vale con las notificaciones".
- **S2 — System notifications when the browser allows it.** With permission
  granted, ATLAS shows a system notification for what is due: on open, when the
  app comes back to the foreground, and through the service worker's periodic
  background sync when the browser provides it.
- **S3 — Permission is asked, never assumed.** The user presses a button to
  enable notifications; ATLAS never asks on load and never re-asks after a
  denial.
- **S4 — Local and free.** No push service, no server-side scheduler, no key,
  no account: the service worker reads the local data. Quote: "quiero primero
  que sea gratis".
- **S5 — Honest about limits.** Browsers throttle background work; ATLAS never
  claims a notification was delivered when the platform may have skipped it,
  and the in-app banner stays as the reliable path.

## Tasks

- T26 — `atlas-core`: due-today selection (`due_between`/`is_due_today`) over
  dated captures with tests, including overdue and future items. Specs: S1, S5.
- T27 — `atlas-server`: `GET /api/due?date=` returning today's and overdue
  items. Specs: S1.
- T28 — `apps/web`: due banner, permission button, service worker notification
  and periodic sync registration. Specs: S1, S2, S3, S4, S5.

## Log

- L35: "Vale con las notificaciones" (approved; deliver notifications next).
- L36 (evidence, worker): T26 RED observed (`tests/due.rs` failed to compile
  before the `due` module), then `cargo test -p atlas-core` 71/71 (4 due tests);
  `cargo test -p atlas-server` 12/12 (1 ignored probe), including
  `GET /api/due?date=` returning today and overdue captures.
  T28: in-app due banner from `/api/due`, explicit permission button (never on
  load, no re-ask after denial), system notifications on open/foreground when
  granted, and service-worker `periodicsync` using only local data via fetch.

- L37 (evidence): worker RED observed; `cargo test -p atlas-core` 71/71,
  `cargo test -p atlas-server` 12/12 (1 ignored probe). Parent rebuilt server +
  web (tsc ok, vite ok) and verified live: `GET /api/due` -> `[]` for today
  (nothing due), `?date=2027-01-02` -> the dentista item, `?date=2027-01-04` ->
  dentista (overdue) plus the bank task, malformed date -> 400. The app exposes
  the "Activar notificaciones" button and does not ask on load.

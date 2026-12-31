# ATLAS — Export to Markdown for Obsidian

Fourth deliverable: ATLAS writes your days, goals and captures as ordinary
Markdown files so an Obsidian vault becomes the human view of your data.

## Specs

- **S1 — One-shot export.** A single action writes the vault: one note per day
  under `diario/YYYY-MM-DD.md`, one note per chosen area under
  `areas/<Area>.md`, and `capturas.md`. Quote: "no se si hay forma de que acceda
  a obsidian o alguna forma de exportar por .md".
- **S2 — Obsidian-native.** Day notes carry YAML frontmatter (`date`, `mood`,
  `done`, `tags`), priorities as GitHub-style task checkboxes (`- [x]` / `- [ ]`)
  and links to the area notes as `[[Area]]`. Area notes link their days as
  `[[YYYY-MM-DD]]`. Quote: "que acceda a obsidian".
- **S3 — Honest about what is empty.** A day with no reading has no mood line;
  a day without a note has no note section; an area without a goal still gets a
  note. Nothing is invented.
- **S4 — Local and portable.** Plain files under a local folder (default
  `data/vault`), overridable with `ATLAS_VAULT`. No cloud, no paid sync.
  Quote: "quiero primero que sea gratis".

## Tasks

- T10 — `atlas-core`: `markdown` module rendering day, area and capture notes,
  with tests. Specs: S2, S3.
- T11 — `atlas-server`: `POST /api/export` writing the vault files and returning
  the list of paths and counts. Specs: S1, S4.
- T12 — `apps/web`: export action on the plan screen with the resulting path.
  Specs: S1.

## Log

- L22: "dale continua" (continue; next agreed step is the Markdown export for
  Obsidian).
- L23 (evidence): worker RED observed (`tests/markdown.rs` failed to compile),
  then `cargo test -p atlas-core` 36/36 (10 markdown + 9 capture + 9 day + 8
  interview); `cargo check -p atlas-server` ok; `tsc` ok. Parent rebuilt and ran
  it for real: `POST /api/export` returned 4 paths, 1 day, 2 areas, 0 captures;
  files observed on disk under `data/vault/`; `diario/2026-12-30.md` carries
  frontmatter `date/mood/done: 2/3/tags`, checkboxes `- [x]` and `[[Salud]]` /
  `[[Proyectos personales]]` links, and omits the note section because no note
  was set; `areas/Salud.md` links back `[[2026-12-30]]`.
- L24 (polish): singular/plural in the export readout ("1 día", not "1 días").

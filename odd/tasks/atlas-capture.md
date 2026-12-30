# ATLAS — Instant capture + identity pass

Second deliverable: one big button to throw anything at ATLAS — an idea, a
task, a reminder, an expense — and have it classified and stored, plus a
visual pass so ATLAS stops looking like a generic dark template.

## Specs

- **S1 — Capture without friction.** One obvious action from anywhere in the
  app: type, dictate or paste something and ATLAS keeps it. Quote (chosen
  option): "Captura instantánea — Un botón gigante para dictar o escribir lo
  que se te cruce la cabeza; ATLAS lo clasifica en idea, tarea, recordatorio o
  gasto y lo guarda."
- **S2 — Classification is free and offline.** No model, no network, no API
  key: the classifier is Rust heuristics over Spanish text. Quote: "quiero
  primero que sea gratis porque solo es para mi ademas no tengo ingresos
  actualmente". An empty capture is rejected and leaves stored data unchanged.
- **S3 — The user stays in control.** Every capture shows its kind and amount,
  and can be discarded. Nothing is silently kept that the user cannot see.
- **S4 — Identity pass.** The hybrid identity must be unmistakable: instrument
  look (hairlines, index numerals, serif readings, astrolabe core), not a
  generic card list. Quote: "se ve un poco generica eso si como se ve la app".

## Tasks

- T4 — `atlas-core`: capture classifier (kind + amount) with tests. Specs: S1,
  S2, S3. Commit `45be0cd`.
- T5 — `atlas-server`: `captures` table, POST/GET/DELETE endpoints. Specs: S2,
  S3. Commit `8c63f6f`.
- T6 — Web: capture sheet with dictation, capture list, and the identity pass.
  Specs: S1, S4. Commit `7cfe1bc`.

## Log

- L15: "dale continua se ve un poco generica eso si como se ve la app"
- L16 (earlier context, option chosen as next step): quick capture is the
  day-to-day feature; the onboarding is already delivered.
- L17 (evidence): `cargo test -p atlas-core` 17/17 (9 capture + 8 interview);
  `tsc --noEmit` ok; `vite build` ok. Live: "Gasté 15000 en comida" -> Gasto
  15000, "Recordame mañana llamar al médico" -> Recordatorio, "Tengo que pagar
  el alquiler" -> Tarea, "Una app para organizar la heladera" -> Idea,
  "$2500 café con leche" -> Gasto 2500; empty body -> 400 and nothing stored;
  discard removed the row. RED observed for T4: the capture tests failed to
  compile before the module existed.
- L18 (defect found in the browser): the fixed capture dock covered the
  interview's answer field on a short viewport. The dock now appears only on
  the plan screen; during the interview capture lives as a `+ anotar` action in
  the top bar.
- L19 (defect found in the browser): the clock rendered as "06:56 p. m." and
  the orb pushed the answer field off screen; forced 24 h and compacted the
  interview layout.

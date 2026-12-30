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
  S2, S3.
- T5 — `atlas-server`: `captures` table, POST/GET/DELETE endpoints. Specs: S2,
  S3.
- T6 — Web: capture sheet with dictation, capture list, and the identity pass.
  Specs: S1, S4.

## Log

- L15: "dale continua se ve un poco generica eso si como se ve la app"
- L16 (earlier context, option chosen as next step): quick capture is the
  day-to-day feature; the onboarding is already delivered.

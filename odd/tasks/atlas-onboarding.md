# ATLAS — Onboarding conversation

Personal life-OS assistant for a single user (Dante). First deliverable: the
onboarding conversation that knows you, builds an editable profile and produces
a first plan that feeds "Tu día de hoy". Rust core, zero-cost, offline-capable.

## Specs

- **S1 — Rust core, zero cost.** All assistant logic runs in Rust with no paid
  service, no API key and no account required. The onboarding works fully
  offline. Quote: "quiero primero que sea gratis porque solo es para mi ademas
  no tengo ingresos actualmente, mi celu tecno camon 40 pro" and "podes usar
  lenguaje rust".
- **S2 — The first screen is a conversation.** Opening ATLAS for the first time
  starts an interview, not a form. Quote (chosen option): "La conversación que
  te conoce — ATLAS te entrevista, arma tu perfil y tu primer plan editable, y
  de ahí sale tu día de hoy."
- **S3 — Five mixed personalities.** ATLAS is one assistant that blends mentor,
  compañero, secretario, analista and entrenador: it asks one thing at a time,
  reflects back what it heard, and proposes rather than orders. Quote: "podes
  usar lenguaje rust, me gusta todas las personalidades asi mezladas".
- **S4 — Identity ATLAS, hybrid visual style.** Deep navy/black surfaces, thin
  lines, muted gold accent, a living core, and RPG-style evolution of the life
  areas. Quote: "me gusta el d" (hybrid: minimalist elegance + animated core +
  RPG evolution).
- **S5 — The interview yields an editable profile and a first plan.** Every
  answer can be changed afterwards; the generated plan lists goals per chosen
  life area and today's three priorities, and is editable.

## Tasks

- T1 — Rust workspace + `atlas-core` interview engine (state machine, plan
  generation, tests). Route: inline. Specs: S1, S2, S3, S5. Commit `cae36e5`.
- T2 — `atlas-server`: axum + SQLite persistence, HTTP API for the interview
  and the profile. Route: inline. Specs: S1, S5. Commit `842a5c5`.
- T3 — Web PWA (React + TypeScript + Vite) with the ATLAS hybrid identity,
  wired to the server. Route: inline. Specs: S2, S4. Commit `b04d6e0`.

## Log

- L1: "quiero hacer un proyecto como para iniciar el año que pueda planear todo
  mas que nada, que ayude a definir todo desde el celu que pueda llevar todo de
  mi dia a dia progreso e ideas que me sirva como un jarvis por asi decirlo"
- L2: "a ver comienza me vas diciendo los caminos y las opciones asi veo lo que
  quiero porque no puedo sacar todo en palabras"
- L3 (chosen): first thing on opening the app → "Un asistente que me ayude a
  decidir".
- L4 (chosen): when told about a tiring day → "Que me ayude a pensar antes de
  decidir", i.e. ATLAS asks before proposing a plan.
- L5: "podes usar lenguaje rust, me gusta todas las personalidades asi mezladas"
- L6: "quiero primero que sea gratis porque solo es para mi ademas no tengo
  ingresos actualmente, mi celu tecno camon 40 pro"
- L7 (chosen): visual identity → "me gusta el d" (híbrido).
- L8 (chosen): name → "ATLAS".
- L9 (chosen): first slice to build → "La conversación que te conoce".
- L10 (chosen): delivery path → "vamos por a" (install Rust now, PWA first,
  APK with Tauri 2 later).
- L11 (observed): machine has Node 24, MSVC (VS 2022), winget, 101 GB free; no
  Rust, no Android SDK, Java 1.8 only.
- L12 (evidence): `cargo test -p atlas-core` 8/8 pass; `cargo build -p
  atlas-server` ok; `npx tsc --noEmit` ok; `vite build` ok. Live run on :8787:
  health 200, interview walked end to end over HTTP and in the browser, goal
  edit persisted, plan regenerated today's three priorities.
- L13 (defect found driving the UI): the priority step rendered no options
  because the client read the chosen areas from `profile`, which is null until
  the interview ends. Fixed with `Interview::chosen_areas()` exposed as
  `areas` in the state DTO; pinned by a new assertion.
- L14 (defect found on reload): the service worker served a cached
  `index.html` pointing at a replaced asset hash, leaving a blank page after a
  rebuild. Fixed: navigation is network-first, cache is offline fallback only.

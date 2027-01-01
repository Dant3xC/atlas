# ATLAS — Talk to your assistant (grounded, offline)

Seventh deliverable: after the interview, ATLAS must be talkable — you say
something, it answers with YOUR data (today's priorities, mood, streak, what
you captured, what you spent, what you wrote) and, for notes, with the
retrieval we already built.

## Specs

- **S1 — ATLAS is talkable after onboarding.** A conversation surface: write or
  dictate something, get an answer. Quote: "quiero que sea util lo que hablamos
  al principio" and, from the first conversation, "Un asistente que me ayude a
  decidir".
- **S2 — Grounded in stored data, never invented.** Every number ATLAS states
  comes from the stored profile, day, captures or goals. A question about your
  notes is answered with retrieved fragments and ATLAS names them as sources.
- **S3 — The five facets, mixed.** Secretary answers what is on today; analyst
  reports money and streak; mentor and trainer respond to "estoy cansado" by
  acknowledging first and asking before proposing, never ordering. Quote:
  "podes usar lenguaje rust, me gusta todas las personalidades asi mezladas".
- **S4 — Free, offline, deterministic.** Intents and answers are Rust over the
  local data plus the existing FTS5 + embeddings retrieval. No LLM, no key, no
  network. Quote: "quiero primero que sea gratis".
- **S5 — It never pretends to understand.** A message ATLAS cannot place is
  answered honestly and offered as a capture instead of a canned reply.

## Tasks

- T20 — `atlas-core`: `assistant` module — intent detection over Spanish
  phrasing and response building from a `Context` struct, with tests. Specs:
  S2, S3, S4, S5.
- T21 — `atlas-server`: `POST /api/assistant` gathering the context (today,
  profile, captures, retrieval) and returning answer + sources. Specs: S1, S2.
- T22 — `apps/web`: conversation surface with the existing voice input. Specs:
  S1.

## Log

- L30: "sigue quiero que sea util lo que hablamos al principio".

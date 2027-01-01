# ATLAS — Tool registry (the dispatcher's menu)

Tenth deliverable: expose what ATLAS can already do as a small, closed set of
tools with a JSON schema, so a small local model only has to pick one and fill
its arguments — never calculate, never recall, never search the internet.

## Specs

- **S1 — A closed tool registry.** Every capability is a named tool with a
  declared schema: `estado_del_dia`, `gastos`, `recordatorio`, `capturas`,
  `buscar`, `nutricion`, `ejercicio`, `registrar_dia`. The registry can be
  listed as JSON so an LLM can be handed the menu. Quote: "que la inteligencia
  artificial tenga todas las herramientas para poder seleccionar".
- **S2 — The tools do the thinking.** Each tool returns a grounded answer
  computed in Rust from stored data; the caller never does arithmetic. Quote:
  "que no necesite pensar, no tiene que ser tan lista de inteligencia
  artificial".
- **S3 — One entry point, two brains.** `POST /api/tools/call` executes a tool by
  name with JSON arguments. The existing deterministic assistant remains the
  default brain; a future local model calls this same endpoint. Quote: "no hay
  que hacer todo desde cero".
- **S4 — Bad input is rejected, not guessed.** An unknown tool, a missing
  required argument or an out-of-range value returns a structured error and
  changes nothing.
- **S5 — Free and offline.** No network, no key. Nutrition and exercise tools
  answer from a small local table until the real datasets are packaged; they
  must say so plainly instead of inventing macros. Quote: "imposible buscar en
  internet, la IA local ya no necesita".

## Tasks

- T29 — `atlas-core`: tool registry — `tool_specs()` returning name/description/
  args schema, `call_tool(name, args, ctx)` returning a grounded result or a
  typed error; tests per spec. Specs: S1, S2, S4, S5.
- T30 — `atlas-server`: `GET /api/tools` (the menu) and `POST /api/tools/call`
  wiring the server-side context. Specs: S1, S3, S4.
- T31 — `apps/web`: show the tool menu in the assistant panel so the user can
  see what ATLAS can do. Specs: S1.

## Log

- L36 (chosen): "Registro de herramientas primero" — cheap, no installs, and it
  makes the local model a drop-in later.

- L38 (evidence): worker 10 tools tests + full suites; parent rebuilt and verified
  live on :8787: `GET /api/tools` lists 8 tools with schemas; `POST
  /api/tools/call` (body `{name, args}`) answered `estado_del_dia`, `gastos`
  ($15000, 1 gasto), `buscar` (heladera, with source), `nutricion` (200 g arroz ->
  260 kcal, and states the packaged dataset is not installed), `ejercicio` (30
  min correr 75 kg -> ~321 kcal, same disclosure); unknown tool -> 400
  `unknown_tool`, unknown arg -> 400 `invalid_argument`, mood 99 -> 400
  `out_of_range`, nothing changed.

# ATLAS

Tu mapa personal. Un asistente que te conoce antes de pedirte nada: empieza
conversando, arma tu perfil y de ahí sale tu primer plan.

## Qué hace hoy

- **La conversación que te conoce**: ATLAS te entrevista paso a paso (cómo te
  sentís, qué áreas querés trabajar, qué querés que cambie en cada una, cuánto
  tiempo real tenés, cómo es un día tuyo, qué es lo primero).
- **Tu perfil y tu plan**: al terminar genera tus metas del año con un primer
  paso concreto por área y "Tu día de hoy" con tres prioridades.
- **Todo editable**: podés reescribir cualquier meta y cambiar tus minutos
  diarios; el plan se recalcula.
- **Captura instantánea**: un botón para soltar lo que se te cruce; ATLAS lo
  clasifica solo en idea, tarea, recordatorio o gasto (con monto) y lo guarda.
  Se puede dictar por micrófono en navegadores que lo soportan.

Funciona **sin internet, sin cuentas, sin API keys y sin costo**. Toda la lógica
corre en Rust (`crates/atlas-core`) y los datos viven en un SQLite local
(`data/atlas.db`). No hay ningún modelo de IA conectado todavía: la entrevista
es un guion adaptativo escrito en Rust.

## Cómo levantarlo

Requisitos: Rust (rustup) y Node 20+.

```bash
# 1. compilar el frontend una vez
cd apps/web && npm install && npx vite build && cd ../..

# 2. levantar el servidor
cargo run -p atlas-server
```

Abrí <http://localhost:8787> en la compu, o desde el celular en la misma red:

```bash
ipconfig   # buscá la IPv4 de tu máquina, por ejemplo 192.168.0.15
# y abrí http://192.168.0.15:8787 en el navegador del celu
```

En el celular podés usar "Agregar a pantalla de inicio" para instalarla como
aplicación (PWA).

Variables opcionales: `ATLAS_PORT` (8787), `ATLAS_DB` (`data/atlas.db`),
`ATLAS_WEB` (`apps/web/dist`).

## Estructura

```
crates/atlas-core     cerebro: máquina de estados de la entrevista y plan
crates/atlas-server   HTTP (axum) + persistencia SQLite + sirve el frontend
apps/web              React + TypeScript + Vite (PWA)
odd/tasks/            documento de trabajo y specs
```

## Tests

```bash
cargo test -p atlas-core
```

## Datos locales de nutrición y ejercicio

Los datasets no se versionan (son artefactos generados). Se regeneran con:

```bash
cargo run -p atlas-datasets
```

Eso descarga y normaliza **USDA FoodData Central Foundation Foods** (dominio
público) y **free-exercise-db** (Unlicense) en `data/datasets/nutrition.sqlite`
y `exercises.sqlite`, con su fuente, licencia y sinónimos en español. Después de
eso, las respuestas de nutrición y ejercicio son offline.

## Próximos pasos

- Despachante local (llama.cpp + GBNF) que elige entre las herramientas de ATLAS.
- APK con Tauri 2 para que no dependa de la computadora encendida.

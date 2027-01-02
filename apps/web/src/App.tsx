import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  AREAS,
  AREA_LABEL,
  addCapture,
  answerInterview,
  askAssistant,
  editGoal,
  editMinutes,
  exportVault,
  getCalendar,
  getCaptures,
  getDatasets,
  getDue,
  getInterview,
  getToday,
  getTools,
  rebuildSearchIndex,
  removeCapture,
  resetInterview,
  searchAtlasSemantic,
  setTodayMood,
  setTodayNote,
  toggleTodayItem,
  type Area,
  type AnswerInput,
  type AssistantSource,
  type CalendarDayDto,
  type CalendarDto,
  type CaptureDto,
  type DatasetStatus,
  type DayDto,
  type ExportDto,
  type SearchHitDto,
  type StateDto,
  type ToolSpec,
} from "./api";

type NotificationSupport = NotificationPermission | "unsupported";

type PeriodicSyncRegistration = ServiceWorkerRegistration & {
  periodicSync?: {
    register: (
      tag: string,
      options?: { minInterval?: number },
    ) => Promise<void>;
  };
};

function notificationSupport(): NotificationSupport {
  if (typeof window === "undefined" || !("Notification" in window)) {
    return "unsupported";
  }
  return Notification.permission;
}

async function registerPeriodicSync() {
  if (!("serviceWorker" in navigator)) return;
  try {
    const registration = (await navigator.serviceWorker
      .ready) as PeriodicSyncRegistration;
    if (!registration.periodicSync) return;
    await registration.periodicSync.register("atlas-due", {
      minInterval: 60 * 60 * 1000,
    });
  } catch {
    /* browsers may throttle or reject background work; the banner stays reliable */
  }
}

async function showDueNotification(items: CaptureDto[], date: string) {
  if (typeof window === "undefined" || !("Notification" in window)) return;
  if (Notification.permission !== "granted" || items.length === 0) return;
  const title =
    items.length === 1
      ? "ATLAS: 1 vencimiento"
      : `ATLAS: ${items.length} vencimientos`;
  const body = items
    .map((item) =>
      item.due_date && item.due_date < date
        ? `${item.text} (venció ${item.due_date})`
        : item.text,
    )
    .join("\n");
  const options: NotificationOptions = {
    body,
    tag: `atlas-due-${date}`,
    icon: "/icon-192.svg",
    badge: "/icon-192.svg",
  };
  try {
    if ("serviceWorker" in navigator) {
      const registration = await navigator.serviceWorker.getRegistration();
      if (registration) {
        await registration.showNotification(title, options);
        return;
      }
    }
    new Notification(title, options);
  } catch {
    /* the platform may skip or reject notifications: never claim delivery */
  }
}

const AREA_INDEX: Record<Area, string> = {
  Salud: "01",
  Trabajo: "02",
  Estudios: "03",
  Dinero: "04",
  Relaciones: "05",
  Proyectos: "06",
  Mente: "07",
};

export default function App() {
  const [state, setState] = useState<StateDto | null>(null);
  const [captures, setCaptures] = useState<CaptureDto[]>([]);
  const [today, setToday] = useState<DayDto | null>(null);
  const [sheetOpen, setSheetOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [now, setNow] = useState(() => new Date());
  const [due, setDue] = useState<CaptureDto[]>([]);
  const [permission, setPermission] =
    useState<NotificationSupport>(() => notificationSupport());

  const refreshDue = useCallback(async (opts?: { notify?: boolean }) => {
    try {
      const date = localDateKey();
      const items = await getDue(date);
      setDue(items);
      if (opts?.notify !== false) {
        await showDueNotification(items, date);
      }
    } catch {
      /* keep showing the last stored due items */
    }
  }, []);

  useEffect(() => {
    getInterview().then(setState).catch((e) => setError(e.message));
    getCaptures().then(setCaptures).catch(() => {});
    const id = setInterval(() => setNow(new Date()), 30_000);
    return () => clearInterval(id);
  }, []);

  useEffect(() => {
    void refreshDue({ notify: true });
    if (notificationSupport() === "granted") void registerPeriodicSync();
    const onVisible = () => {
      if (document.visibilityState !== "visible") return;
      setNow(new Date());
      void refreshDue({ notify: true });
    };
    const onFocus = () => {
      setNow(new Date());
      void refreshDue({ notify: true });
    };
    document.addEventListener("visibilitychange", onVisible);
    window.addEventListener("focus", onFocus);
    return () => {
      document.removeEventListener("visibilitychange", onVisible);
      window.removeEventListener("focus", onFocus);
    };
  }, [refreshDue]);

  useEffect(() => {
    void refreshDue({ notify: false });
  }, [captures, refreshDue]);

  const enableNotifications = useCallback(async () => {
    if (notificationSupport() !== "default") return;
    try {
      const result = await Notification.requestPermission();
      setPermission(result);
      if (result === "granted") {
        await registerPeriodicSync();
        await refreshDue({ notify: true });
      }
    } catch {
      setPermission(notificationSupport());
    }
  }, [refreshDue]);

  const send = useCallback(async (answer: AnswerInput) => {
    setBusy(true);
    setError(null);
    try {
      setState(await answerInterview(answer));
    } catch (e) {
      setError(e instanceof Error ? e.message : "Error inesperado");
    } finally {
      setBusy(false);
    }
  }, []);

  const restart = useCallback(async () => {
    setBusy(true);
    try {
      setState(await resetInterview());
    } finally {
      setBusy(false);
    }
  }, []);

  const isDone = state?.done === true;
  useEffect(() => {
    if (!isDone) {
      setToday(null);
      return;
    }
    getToday().then(setToday).catch((e) => setError(e.message));
  }, [isDone]);

  if (!state) {
    return (
      <div className="app">
        <div className="core-wrap">
          <Core mode="thinking" />
        </div>
        {error && <p className="error">{error}</p>}
      </div>
    );
  }

  const done = state.done;

  return (
    <div className="app">
      <TopBar
        now={now}
        done={done}
        onRestart={restart}
        onCapture={() => setSheetOpen(true)}
        busy={busy}
      />

      <DuePanel
        items={due}
        today={localDateKey(now)}
        permission={permission}
        onEnable={enableNotifications}
      />

      <div className="core-wrap">
        <Core mode={busy ? "thinking" : done ? "done" : "idle"} />
      </div>

      {done && state.plan && state.profile ? (
        <PlanView
          state={state}
          today={today}
          captures={captures}
          onRefresh={setState}
          onToday={setToday}
          onDrop={(id) => removeCapture(id).then(setCaptures)}
        />
      ) : (
        <div className="convo fade-in" key={state.answers}>
          <span className="step-index">
            {state.answers === 0 ? "Primer contacto" : `Paso ${state.answers + 1}`}
          </span>
          <p className="say">{state.prompt.text}</p>
          <AnswerForm state={state} busy={busy} onAnswer={send} />
        </div>
      )}

      {error && <p className="error">{error}</p>}

      {done && (
        <Dock count={captures.length} onOpen={() => setSheetOpen(true)} />
      )}

      {sheetOpen && (
        <CaptureSheet
          captures={captures}
          onChange={setCaptures}
          onClose={() => setSheetOpen(false)}
        />
      )}
    </div>
  );
}

/* ---------- due ---------- */

function DuePanel({
  items,
  today,
  permission,
  onEnable,
}: {
  items: CaptureDto[];
  today: string;
  permission: NotificationSupport;
  onEnable: () => void;
}) {
  if (items.length === 0 && permission !== "default") return null;
  return (
    <section className={`due-panel ${items.length > 0 ? "has-due" : ""}`}>
      {items.length > 0 && (
        <div className="due-banner">
          <div className="due-banner-head">
            <span className="due-banner-title">Vencen hoy o antes</span>
            <span className="badge">{items.length}</span>
          </div>
          <div className="due-list">
            {items.map((item) => (
              <div className="due-item" key={item.id}>
                <span className="due-item-text">{item.text}</span>
                {item.due_date && (
                  <span className="due-item-date">
                    {item.due_date < today ? "venció" : "vence"} {item.due_date}
                  </span>
                )}
              </div>
            ))}
          </div>
        </div>
      )}
      <div className="due-notify">
        {permission === "granted" ? (
          <span className="due-notify-note">
            Notificaciones del sistema activas. El navegador puede postergarlas; este aviso siempre aparece.
          </span>
        ) : permission === "denied" ? (
          <span className="due-notify-note">
            Las notificaciones están bloqueadas en este navegador. El aviso de arriba sigue funcionando.
          </span>
        ) : permission === "unsupported" ? (
          <span className="due-notify-note">
            Este navegador no ofrece notificaciones del sistema. El aviso de arriba sigue funcionando.
          </span>
        ) : (
          <button className="text-action due-enable" onClick={onEnable}>
            Activar notificaciones
          </button>
        )}
      </div>
    </section>
  );
}

/* ---------- chrome ---------- */

function TopBar({
  now,
  done,
  onRestart,
  onCapture,
  busy,
}: {
  now: Date;
  done: boolean;
  onRestart: () => void;
  onCapture: () => void;
  busy: boolean;
}) {
  const clock = now.toLocaleTimeString("es-AR", {
    hour: "2-digit",
    minute: "2-digit",
    hour12: false,
  });
  return (
    <header className="topbar">
      <div className="brand">
        <span className="brand-name">Atlas</span>
        <span className="brand-sub">mapa personal</span>
      </div>
      <div className="readout">
        <div>
          <b>{clock}</b> · {done ? "plan listo" : "entrevista"}
        </div>
        <div>
          {done && !busy ? (
            <button className="text-action" onClick={onRestart}>
              Empezar de nuevo
            </button>
          ) : done ? (
            <span>local · sin nube</span>
          ) : (
            <button className="text-action" onClick={onCapture}>
              + anotar
            </button>
          )}
        </div>
      </div>
    </header>
  );
}

function Core({ mode }: { mode: "idle" | "thinking" | "done" }) {
  const ticks = useMemo(
    () =>
      Array.from({ length: 36 }, (_, i) => {
        const angle = (i * 10 * Math.PI) / 180;
        const major = i % 3 === 0;
        const inner = major ? 80 : 84;
        return {
          x1: 120 + Math.cos(angle) * inner,
          y1: 120 + Math.sin(angle) * inner,
          x2: 120 + Math.cos(angle) * 91,
          y2: 120 + Math.sin(angle) * 91,
          major,
        };
      }),
    [],
  );

  return (
    <div className={`core ${mode === "idle" ? "" : mode}`}>
      <svg className="core-rings" viewBox="0 0 240 240" aria-hidden="true">
        <circle cx="120" cy="120" r="70" className="ring ring-inner" />
        <circle cx="120" cy="120" r="96" className="ring" />
        <g className="core-spin">
          {ticks.map((t, i) => (
            <line
              key={i}
              x1={t.x1}
              y1={t.y1}
              x2={t.x2}
              y2={t.y2}
              className={t.major ? "tick tick-major" : "tick"}
            />
          ))}
          <circle cx="120" cy="24" r="2" fill="var(--gold)" opacity="0.8" />
        </g>
      </svg>
      <div className="core-orb" />
    </div>
  );
}

/* ---------- interview ---------- */

function AnswerForm({
  state,
  busy,
  onAnswer,
}: {
  state: StateDto;
  busy: boolean;
  onAnswer: (a: AnswerInput) => void;
}) {
  const { kind } = state.prompt;

  if (kind === "score") {
    return (
      <div className="answers">
        <div className="scale">
          {[1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map((n) => (
            <button
              key={n}
              className="tile"
              disabled={busy}
              onClick={() => onAnswer({ type: "score", value: n })}
            >
              {n}
            </button>
          ))}
        </div>
      </div>
    );
  }

  if (kind === "areas") return <AreasPicker busy={busy} onAnswer={onAnswer} />;
  if (kind === "goal" || kind === "normal_day") {
    return (
      <TextAnswer
        busy={busy}
        placeholder={
          kind === "goal" ? "Contame con tus palabras…" : "Mañana, tarde y noche…"
        }
        onAnswer={onAnswer}
      />
    );
  }
  if (kind === "minutes") return <MinutesAnswer busy={busy} onAnswer={onAnswer} />;
  if (kind === "priority") {
    return (
      <div className="answers">
        <div className="tiles">
          {state.areas.map((area) => (
            <button
              key={area}
              className="tile"
              disabled={busy}
              onClick={() => onAnswer({ type: "area", area })}
            >
              <span className="tile-index">{AREA_INDEX[area]}</span>
              {AREA_LABEL[area]}
            </button>
          ))}
        </div>
      </div>
    );
  }

  return null;
}

function AreasPicker({
  busy,
  onAnswer,
}: {
  busy: boolean;
  onAnswer: (a: AnswerInput) => void;
}) {
  const [picked, setPicked] = useState<Area[]>([]);
  const toggle = (area: Area) =>
    setPicked((prev) =>
      prev.includes(area) ? prev.filter((a) => a !== area) : [...prev, area],
    );

  return (
    <div className="answers">
      <div className="tiles">
        {AREAS.map((area) => (
          <button
            key={area}
            className="tile"
            aria-pressed={picked.includes(area)}
            onClick={() => toggle(area)}
          >
            <span className="tile-index">{AREA_INDEX[area]}</span>
            {AREA_LABEL[area]}
          </button>
        ))}
      </div>
      <button
        className="accept"
        disabled={busy || picked.length === 0}
        onClick={() => onAnswer({ type: "areas", areas: picked })}
      >
        Seguir
      </button>
    </div>
  );
}

function TextAnswer({
  busy,
  placeholder,
  onAnswer,
}: {
  busy: boolean;
  placeholder: string;
  onAnswer: (a: AnswerInput) => void;
}) {
  const [text, setText] = useState("");
  const submit = () => {
    if (text.trim()) {
      onAnswer({ type: "text", value: text.trim() });
      setText("");
    }
  };
  return (
    <div className="answers">
      <textarea
        rows={3}
        value={text}
        placeholder={placeholder}
        onChange={(e) => setText(e.target.value)}
      />
      <button className="accept" disabled={busy || !text.trim()} onClick={submit}>
        Seguir
      </button>
    </div>
  );
}

function MinutesAnswer({
  busy,
  onAnswer,
}: {
  busy: boolean;
  onAnswer: (a: AnswerInput) => void;
}) {
  const [minutes, setMinutes] = useState(30);
  return (
    <div className="answers">
      <div className="scale">
        {[15, 20, 30, 45, 60, 90].map((n) => (
          <button
            key={n}
            className="tile"
            aria-pressed={minutes === n}
            onClick={() => setMinutes(n)}
          >
            {n}
          </button>
        ))}
      </div>
      <button
        className="accept"
        disabled={busy}
        onClick={() => onAnswer({ type: "minutes", value: minutes })}
      >
        Seguir con {minutes} minutos
      </button>
    </div>
  );
}

/* ---------- plan ---------- */

function PlanView({
  state,
  today,
  captures,
  onRefresh,
  onToday,
  onDrop,
}: {
  state: StateDto;
  today: DayDto | null;
  captures: CaptureDto[];
  onRefresh: (s: StateDto) => void;
  onToday: (day: DayDto) => void;
  onDrop: (id: number) => void;
}) {
  const plan = state.plan!;
  const profile = state.profile!;
  const [editing, setEditing] = useState<Area | null>(null);
  const [draft, setDraft] = useState("");
  const [minutes, setMinutes] = useState(profile.daily_minutes);
  const [busy, setBusy] = useState(false);
  const [todayBusy, setTodayBusy] = useState(false);
  const [todayError, setTodayError] = useState<string | null>(null);
  const [noteDraft, setNoteDraft] = useState(today?.note ?? "");
  const [exporting, setExporting] = useState(false);
  const [exported, setExported] = useState<ExportDto | null>(null);
  const [exportError, setExportError] = useState<string | null>(null);

  useEffect(() => {
    setNoteDraft(today?.note ?? "");
  }, [today?.note]);

  const saveGoal = async (area: Area) => {
    setBusy(true);
    try {
      onRefresh(await editGoal(area, draft));
      setEditing(null);
    } finally {
      setBusy(false);
    }
  };

  const saveMinutes = async () => {
    setBusy(true);
    try {
      onRefresh(await editMinutes(minutes));
    } finally {
      setBusy(false);
    }
  };

  const runToday = async (action: () => Promise<DayDto>) => {
    setTodayBusy(true);
    setTodayError(null);
    try {
      onToday(await action());
    } catch (e) {
      setTodayError(e instanceof Error ? e.message : "Error inesperado");
    } finally {
      setTodayBusy(false);
    }
  };

  const runExport = async () => {
    setExporting(true);
    setExportError(null);
    try {
      setExported(await exportVault());
    } catch (e) {
      setExportError(e instanceof Error ? e.message : "Error inesperado");
    } finally {
      setExporting(false);
    }
  };

  return (
    <div className="plan fade-in">
      <AssistantPanel />
      <SearchPanel />

      <section className="section">
        <div className="section-label">Tu día de hoy</div>
        {today ? (
          <>
            <div className="panel">
              <div className="today-head">
                <span className="today-progress">
                  {today.done_count}/{today.total}
                </span>
                {today.closed && <span className="badge">Día cerrado</span>}
              </div>
              <div className="today-items">
                {today.items.map((item, i) => (
                  <button
                    key={i}
                    className={`today-item ${item.done ? "is-done" : ""}`}
                    aria-pressed={item.done}
                    disabled={todayBusy}
                    onClick={() => runToday(() => toggleTodayItem(i))}
                  >
                    <span className="today-check" aria-hidden="true">
                      {item.done ? "✓" : String(i + 1).padStart(2, "0")}
                    </span>
                    <span className="today-text">{item.text}</span>
                  </button>
                ))}
              </div>
            </div>

            <div className="panel today-reading">
              <div className="today-reading-label">¿Cómo te fue?</div>
              <div className="scale">
                {[1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map((n) => (
                  <button
                    key={n}
                    className="tile"
                    aria-pressed={today.mood === n}
                    disabled={todayBusy}
                    onClick={() => runToday(() => setTodayMood(n))}
                  >
                    {n}
                  </button>
                ))}
              </div>
              {today.mood != null && (
                <p className="empty-note">Día cerrado con {today.mood}/10.</p>
              )}
              <textarea
                rows={2}
                value={noteDraft}
                placeholder="Una nota de tu día (opcional)"
                onChange={(e) => setNoteDraft(e.target.value)}
              />
              <button
                className="accept"
                disabled={todayBusy}
                onClick={() => runToday(() => setTodayNote(noteDraft))}
              >
                Guardar nota
              </button>
              {todayError && <p className="error">{todayError}</p>}
            </div>
          </>
        ) : (
          <div className="panel">
            <p className="empty-note">Cargando tu día…</p>
          </div>
        )}
      </section>

      <section className="section">
        <div className="section-label">Calendario</div>
        <CalendarPanel today={today} captures={captures} />
      </section>

      <section className="section">
        <div className="section-label">Tus metas del año</div>
        <div className="goals">
          {plan.goals.map((goal) => (
            <div className={`goal ${goal.is_priority ? "is-priority" : ""}`} key={goal.area}>
              <div className="goal-head">
                <span className="goal-area">
                  {AREA_INDEX[goal.area]} · {AREA_LABEL[goal.area]}
                </span>
                {goal.is_priority && <span className="badge">Prioridad</span>}
              </div>
              {editing === goal.area ? (
                <div className="edit-row">
                  <input
                    autoFocus
                    value={draft}
                    onChange={(e) => setDraft(e.target.value)}
                  />
                  <button
                    className="accept"
                    style={{ width: "auto", padding: "0 14px" }}
                    disabled={busy || !draft.trim()}
                    onClick={() => saveGoal(goal.area)}
                  >
                    OK
                  </button>
                </div>
              ) : (
                <>
                  <p className="goal-text">{goal.text}</p>
                  <p className="goal-step">{goal.first_step}</p>
                  <button
                    className="link-btn"
                    onClick={() => {
                      setEditing(goal.area);
                      setDraft(goal.text);
                    }}
                  >
                    Editar
                  </button>
                </>
              )}
            </div>
          ))}
        </div>
      </section>

      <section className="section">
        <div className="section-label">Tu evolución</div>
        <div className="readings">
          <div className="reading">
            <div className="reading-value">{profile.check_in}/10</div>
            <div className="reading-label">Hoy</div>
          </div>
          <div className="reading">
            <div className="reading-value">{plan.goals.length}</div>
            <div className="reading-label">Áreas</div>
          </div>
          <div className="reading">
            <div className="reading-value">{profile.daily_minutes}</div>
            <div className="reading-label">Min/día</div>
          </div>
          <div className="reading">
            <div className="reading-value">{today?.streak ?? 0}</div>
            <div className="reading-label">Racha</div>
          </div>
        </div>
        <div className="panel" style={{ marginTop: 12 }}>
          <div className="edit-row">
            <input
              type="number"
              min={1}
              max={1440}
              value={minutes}
              onChange={(e) => setMinutes(Number(e.target.value))}
            />
            <button
              className="accept"
              style={{ width: "auto", padding: "0 16px" }}
              disabled={busy}
              onClick={saveMinutes}
            >
              Cambiar
            </button>
          </div>
        </div>
      </section>

      <section className="section">
        <div className="section-label">Obsidian</div>
        <div className="panel">
          <p className="empty-note">
            Exporta tus días, áreas y capturas como notas Markdown a tu carpeta local.
          </p>
          <button
            className="accept"
            disabled={exporting}
            onClick={runExport}
            style={{ marginTop: 10 }}
          >
            {exporting ? "Exportando…" : "Exportar a Obsidian"}
          </button>
          {exported && (
            <div style={{ marginTop: 12 }}>
              <p className="empty-note">
                {exported.days} {exported.days === 1 ? "día" : "días"} · {exported.areas}{" "}
                {exported.areas === 1 ? "área" : "áreas"} · {exported.captures}{" "}
                capturas
              </p>
              <ul className="export-paths">
                {exported.paths.map((path) => (
                  <li key={path}>{path}</li>
                ))}
              </ul>
            </div>
          )}
          {exportError && <p className="error">{exportError}</p>}
        </div>
      </section>

      <section className="section">
        <div className="section-label">Lo que soltaste</div>
        {captures.length === 0 ? (
          <p className="empty-note">Todavía nada. Anotá lo que se te cruce abajo.</p>
        ) : (
          <CaptureList captures={captures} onDrop={onDrop} />
        )}
      </section>
    </div>
  );
}

/* ---------- calendar ---------- */

const MONTH_NAMES = [
  "enero",
  "febrero",
  "marzo",
  "abril",
  "mayo",
  "junio",
  "julio",
  "agosto",
  "septiembre",
  "octubre",
  "noviembre",
  "diciembre",
];

const WEEKDAY_HEADERS = ["lun", "mar", "mié", "jue", "vie", "sáb", "dom"];

function pad2(n: number) {
  return String(n).padStart(2, "0");
}

function localDateKey(date = new Date()) {
  return `${date.getFullYear()}-${pad2(date.getMonth() + 1)}-${pad2(date.getDate())}`;
}

function localMonthKey() {
  const now = new Date();
  return `${now.getFullYear()}-${pad2(now.getMonth() + 1)}`;
}

function shiftMonth(month: string, delta: number) {
  const [yearStr, monthStr] = month.split("-");
  const date = new Date(Date.UTC(Number(yearStr), Number(monthStr) - 1 + delta, 1));
  return `${date.getUTCFullYear()}-${pad2(date.getUTCMonth() + 1)}`;
}

function monthCells(month: string) {
  const [yearStr, monthStr] = month.split("-");
  const year = Number(yearStr);
  const mon = Number(monthStr);
  const first = new Date(Date.UTC(year, mon - 1, 1));
  const blanks = (first.getUTCDay() + 6) % 7; // Monday first.
  const total = new Date(Date.UTC(year, mon, 0)).getUTCDate();
  const cells = Array.from({ length: total }, (_, i) => {
    const day = i + 1;
    return { date: `${month}-${pad2(day)}`, day };
  });
  return { blanks, cells };
}

function monthLabel(month: string) {
  const [yearStr, monthStr] = month.split("-");
  const name = MONTH_NAMES[Number(monthStr) - 1] ?? monthStr;
  return `${name} ${yearStr}`;
}

function dayLabel(date: string) {
  const [, monthStr, dayStr] = date.split("-");
  const name = MONTH_NAMES[Number(monthStr) - 1] ?? monthStr;
  return `${Number(dayStr)} de ${name}`;
}

function CalendarPanel({
  today,
  captures,
}: {
  today: DayDto | null;
  captures: CaptureDto[];
}) {
  const [month, setMonth] = useState(
    () => today?.date.slice(0, 7) ?? localMonthKey(),
  );
  const [calendar, setCalendar] = useState<CalendarDto | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);
    getCalendar(month)
      .then((data) => {
        if (!cancelled) {
          setCalendar(data);
          setError(null);
        }
      })
      .catch((e) => {
        if (!cancelled) {
          setCalendar(null);
          setError(e instanceof Error ? e.message : "Error inesperado");
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [month, today, captures]);

  const byDate = useMemo(() => {
    const map = new Map<string, CalendarDayDto>();
    calendar?.days.forEach((day) => map.set(day.date, day));
    return map;
  }, [calendar]);

  const { blanks, cells } = useMemo(() => monthCells(month), [month]);
  const selectedDay = selected ? byDate.get(selected) : undefined;

  const goMonth = (delta: number) => {
    setSelected(null);
    setMonth((prev) => shiftMonth(prev, delta));
  };

  return (
    <div className="calendar-panel">
      <div className="calendar-head">
        <button
          className="calendar-nav"
          onClick={() => goMonth(-1)}
          aria-label="Mes anterior"
        >
          ‹
        </button>
        <div className="calendar-month">{monthLabel(month)}</div>
        <button
          className="calendar-nav"
          onClick={() => goMonth(1)}
          aria-label="Mes siguiente"
        >
          ›
        </button>
      </div>

      <div className="calendar-grid">
        {WEEKDAY_HEADERS.map((label) => (
          <div className="calendar-weekday" key={label}>
            {label}
          </div>
        ))}
        {Array.from({ length: blanks }, (_, i) => (
          <div className="calendar-cell is-blank" key={`blank-${i}`} />
        ))}
        {cells.map(({ date, day }) => {
          const entry = byDate.get(date);
          const hasProgress = (entry?.done_count ?? 0) > 0;
          const closed = entry?.closed ?? false;
          const dueCount = entry?.due.length ?? 0;
          const active = Boolean(entry);
          return (
            <button
              key={date}
              className={[
                "calendar-cell",
                active ? "has-data" : "",
                today?.date === date ? "is-today" : "",
                selected === date ? "is-selected" : "",
                hasProgress ? "has-progress" : "",
                closed ? "is-closed" : "",
                dueCount > 0 ? "has-due" : "",
              ]
                .filter(Boolean)
                .join(" ")}
              onClick={() => setSelected(date)}
              aria-label={`${day} de ${monthLabel(month)}`}
            >
              <span className="calendar-day">{day}</span>
              <span className="calendar-marks">
                {hasProgress && (
                  <span className="calendar-mark mark-progress">
                    {entry!.done_count}/{entry!.total}
                  </span>
                )}
                {closed && (
                  <span className="calendar-mark mark-closed">
                    {entry?.mood != null ? `${entry.mood}/10` : "✓"}
                  </span>
                )}
                {dueCount > 0 && (
                  <span className="calendar-mark mark-due">• {dueCount}</span>
                )}
              </span>
            </button>
          );
        })}
      </div>

      {loading && <p className="empty-note">Cargando calendario…</p>}
      {error && <p className="error">{error}</p>}

      <div className="calendar-legend">
        <span>1/3 prioridades</span>
        <span>8/10 cerrado</span>
        <span>• vencimientos</span>
      </div>

      {selected && (
        <div className="calendar-detail panel">
          <div className="calendar-detail-head">
            <span className="today-progress">{dayLabel(selected)}</span>
            {selectedDay?.closed && <span className="badge">Día cerrado</span>}
          </div>
          {selectedDay ? (
            <>
              {selectedDay.items.length > 0 ? (
                <div className="today-items">
                  {selectedDay.items.map((item, i) => (
                    <div
                      key={i}
                      className={`today-item calendar-detail-item ${item.done ? "is-done" : ""}`}
                    >
                      <span className="today-check" aria-hidden="true">
                        {item.done ? "✓" : String(i + 1).padStart(2, "0")}
                      </span>
                      <span className="today-text">{item.text}</span>
                    </div>
                  ))}
                </div>
              ) : (
                <p className="empty-note">Sin prioridades.</p>
              )}

              <p className="calendar-detail-reading">
                {selectedDay.mood != null
                  ? `Lectura: ${selectedDay.mood}/10`
                  : "Sin lectura."}
              </p>

              {selectedDay.note && (
                <p className="calendar-detail-note">{selectedDay.note}</p>
              )}

              {selectedDay.due.length > 0 && (
                <div className="calendar-due">
                  <div className="today-reading-label">Vence este día</div>
                  <div className="capture-list">
                    {selectedDay.due.map((capture) => (
                      <div className="capture-item" key={capture.id}>
                        <span className={kindClass(capture.kind)}>
                          {capture.kind}
                        </span>
                        <span className="capture-text">{capture.text}</span>
                        <span className="capture-amount">vence</span>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </>
          ) : (
            <p className="empty-note">Sin datos este día.</p>
          )}
        </div>
      )}
    </div>
  );
}

/* ---------- assistant ---------- */

interface SpeechRecognitionLike {
  lang: string;
  continuous: boolean;
  interimResults: boolean;
  start: () => void;
  stop: () => void;
  onresult: (e: { results: ArrayLike<ArrayLike<{ transcript: string }>> }) => void;
  onend: () => void;
  onerror: () => void;
}

function useDictation(
  onTranscript: (transcript: string) => void,
  onError: (message: string) => void,
) {
  const [listening, setListening] = useState(false);
  const recognitionRef = useRef<{ stop?: () => void } | null>(null);
  const dictate = () => {
    const w = window as unknown as {
      webkitSpeechRecognition?: new () => SpeechRecognitionLike;
    };
    const Engine = w.webkitSpeechRecognition;
    if (!Engine) {
      onError("Este navegador no permite dictar. Escribilo.");
      return;
    }
    if (listening) {
      recognitionRef.current?.stop?.();
      setListening(false);
      return;
    }
    const rec = new Engine();
    rec.lang = "es-AR";
    rec.continuous = false;
    rec.interimResults = false;
    rec.onresult = (e) => {
      onTranscript(e.results[0][0].transcript);
    };
    rec.onend = () => setListening(false);
    rec.onerror = () => {
      setListening(false);
      onError("No pude escucharte. Probá de nuevo.");
    };
    recognitionRef.current = rec;
    setListening(true);
    rec.start();
  };
  return { listening, dictate };
}

interface AssistantMessage {
  id: number;
  role: "user" | "assistant";
  text: string;
  sources?: AssistantSource[];
}

function AssistantPanel() {
  const [messages, setMessages] = useState<AssistantMessage[]>([]);
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [tools, setTools] = useState<ToolSpec[]>([]);
  const [toolsError, setToolsError] = useState<string | null>(null);
  const [datasets, setDatasets] = useState<DatasetStatus[]>([]);
  const nextId = useRef(0);
  const { listening, dictate } = useDictation(
    (transcript) => setText((prev) => (prev ? `${prev} ${transcript}` : transcript)),
    (message) => setError(message),
  );

  useEffect(() => {
    getTools()
      .then(setTools)
      .catch((e) =>
        setToolsError(e instanceof Error ? e.message : "Error inesperado"),
      );
    getDatasets()
      .then(setDatasets)
      .catch(() => setDatasets([]));
  }, []);

  const send = async () => {
    const message = text.trim();
    if (!message || busy) return;
    setBusy(true);
    setError(null);
    const userId = nextId.current++;
    setMessages((prev) => [...prev, { id: userId, role: "user", text: message }]);
    setText("");
    try {
      const reply = await askAssistant(message);
      setMessages((prev) => [
        ...prev,
        {
          id: nextId.current++,
          role: "assistant",
          text: reply.answer,
          sources: reply.sources,
        },
      ]);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Error inesperado");
      setMessages((prev) => [
        ...prev,
        {
          id: nextId.current++,
          role: "assistant",
          text: "No pude responderte ahora. Probá de nuevo.",
        },
      ]);
    } finally {
      setBusy(false);
    }
  };

  return (
    <section className="section">
      <div className="section-label">Hablá con ATLAS</div>
      <div className="tool-menu">
        <div className="tool-menu-head">
          <span>Herramientas de ATLAS</span>
          {tools.length > 0 && <span className="badge">{tools.length}</span>}
        </div>
        {toolsError && <p className="error">{toolsError}</p>}
        {datasets.length > 0 && (
          <ul className="dataset-status" aria-label="Estado de los datasets">
            {datasets.map((dataset) => (
              <li
                className={`dataset-status-item ${dataset.installed ? "is-installed" : "is-missing"}`}
                key={dataset.id}
              >
                <span className="dataset-status-label">{dataset.label}</span>
                {dataset.installed ? (
                  <span className="dataset-status-detail">
                    instalado ({dataset.entries} entradas) · fuente:{" "}
                    {dataset.source ?? "sin fuente"}
                    {dataset.license ? ` · ${dataset.license}` : ""}
                  </span>
                ) : (
                  <span className="dataset-status-detail">
                    no instalado · se usa la tabla mínima
                  </span>
                )}
              </li>
            ))}
          </ul>
        )}
        {tools.length > 0 && (
          <ul className="tool-list">
            {tools.map((tool) => {
              const required = tool.args.required ?? [];
              const args = Object.keys(tool.args.properties ?? {});
              return (
                <li className="tool-item" key={tool.name}>
                  <div className="tool-head">
                    <code className="tool-name">{tool.name}</code>
                    <span className="tool-args">
                      {args.length === 0
                        ? "sin argumentos"
                        : args
                            .map((arg) =>
                              required.includes(arg) ? `${arg}*` : arg,
                            )
                            .join(", ")}
                    </span>
                  </div>
                  <p className="tool-description">{tool.description}</p>
                </li>
              );
            })}
          </ul>
        )}
      </div>
      {messages.length > 0 && (
        <div className="assistant-thread">
          {messages.map((m) => (
            <div key={m.id} className={`assistant-msg is-${m.role}`}>
              <span className="assistant-role">
                {m.role === "user" ? "Vos" : "ATLAS"}
              </span>
              <p className="assistant-text">{m.text}</p>
              {m.sources && m.sources.length > 0 && (
                <ul className="assistant-sources">
                  {m.sources.map((s, i) => (
                    <li key={`${s.kind}-${s.source}-${i}`}>
                      <span className="assistant-source-kind">{s.kind}</span>{" "}
                      {s.source}
                    </li>
                  ))}
                </ul>
              )}
            </div>
          ))}
        </div>
      )}
      <div className="panel assistant-input">
        <div className="edit-row">
          <input
            type="text"
            value={text}
            aria-label="Mensaje para ATLAS"
            placeholder="Preguntale a ATLAS por tu día, tus gastos o lo que anotaste…"
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") {
                e.preventDefault();
                send();
              }
            }}
          />
          <button
            className="accept"
            style={{ width: "auto", padding: "0 16px" }}
            disabled={busy || !text.trim()}
            onClick={send}
          >
            {busy ? "…" : "Enviar"}
          </button>
          <button
            className={`mic-btn ${listening ? "is-live" : ""}`}
            onClick={() => {
              setError(null);
              dictate();
            }}
            title="Dictar"
          >
            {listening ? "Escuchando" : "Dictar"}
          </button>
        </div>
        {error && <p className="error">{error}</p>}
      </div>
    </section>
  );
}

/* ---------- search ---------- */

const SEARCH_KIND_LABEL: Record<SearchHitDto["kind"], string> = {
  captura: "Captura",
  nota: "Nota",
  meta: "Meta",
};

function SearchPanel() {
  const [query, setQuery] = useState("");
  const [hits, setHits] = useState<SearchHitDto[]>([]);
  const [searching, setSearching] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [semanticNotice, setSemanticNotice] = useState<string | null>(null);
  const [rebuilding, setRebuilding] = useState(false);
  const [revision, setRevision] = useState(0);

  useEffect(() => {
    const q = query.trim();
    if (!q) {
      setHits([]);
      setError(null);
      setSemanticNotice(null);
      setSearching(false);
      return;
    }
    let cancelled = false;
    setSearching(true);
    const id = window.setTimeout(() => {
      searchAtlasSemantic(q)
        .then((results) => {
          if (!cancelled) {
            setHits(results.hits);
            setSemanticNotice(results.semantic_ok ? null : results.semantic_message);
            setError(null);
          }
        })
        .catch((e) => {
          if (!cancelled) {
            setHits([]);
            setSemanticNotice(null);
            setError(e instanceof Error ? e.message : "Error inesperado");
          }
        })
        .finally(() => {
          if (!cancelled) setSearching(false);
        });
    }, 200);
    return () => {
      cancelled = true;
      window.clearTimeout(id);
    };
  }, [query, revision]);

  const rebuild = async () => {
    setRebuilding(true);
    setError(null);
    try {
      await rebuildSearchIndex();
      setRevision((n) => n + 1);
    } catch (e) {
      setError(e instanceof Error ? e.message : "Error inesperado");
    } finally {
      setRebuilding(false);
    }
  };

  return (
    <section className="section">
      <div className="section-label">Buscar</div>
      <input
        type="text"
        value={query}
        aria-label="Buscar en ATLAS"
        placeholder="Capturas, notas y metas…"
        onChange={(e) => setQuery(e.target.value)}
      />
      {query.trim() && (
        <div className="search-results">
          {searching && <p className="empty-note">Buscando…</p>}
          {!searching && error && <p className="error">{error}</p>}
          {!searching && semanticNotice && (
            <div className="search-hit">
              <span className="search-kind">Aviso</span>
              <span className="search-text">{semanticNotice}</span>
              <span className="search-source">
                <button className="link-btn" disabled={rebuilding} onClick={rebuild}>
                  {rebuilding ? "Reconstruyendo índice…" : "Reconstruir índice semántico"}
                </button>
              </span>
            </div>
          )}
          {!searching && !error && hits.length === 0 && (
            <p className="empty-note">Sin resultados.</p>
          )}
          {hits.map((hit, i) => (
            <div className="search-hit" key={`${hit.kind}-${hit.source}-${i}`}>
              <span className="search-kind">{SEARCH_KIND_LABEL[hit.kind]}</span>
              <span className="search-text">{hit.text}</span>
              <span className="search-source">
                {hit.source} · {hit.mode === "semantic" ? "semántico" : "palabras clave"}
              </span>
            </div>
          ))}
        </div>
      )}
    </section>
  );
}

/* ---------- captures ---------- */

function kindClass(kind: string) {
  return `capture-kind k-${kind.toLowerCase()}`;
}

function CaptureList({
  captures,
  onDrop,
}: {
  captures: CaptureDto[];
  onDrop: (id: number) => void;
}) {
  return (
    <div className="capture-list">
      {captures.map((c) => (
        <div className="capture-item" key={c.id}>
          <span className={kindClass(c.kind)}>{c.kind}</span>
          <span className="capture-text">
            {c.text}
            {c.due_date && (
              <span className="capture-due"> · vence {c.due_date}</span>
            )}
          </span>
          <span style={{ display: "flex", gap: 10, alignItems: "baseline" }}>
            {c.amount != null && (
              <span className="capture-amount">
                {c.amount.toLocaleString("es-AR")}
              </span>
            )}
            <button
              className="capture-drop"
              title="Descartar"
              onClick={() => onDrop(c.id)}
            >
              ✕
            </button>
          </span>
        </div>
      ))}
    </div>
  );
}

function Dock({ count, onOpen }: { count: number; onOpen: () => void }) {
  return (
    <div className="dock">
      <div className="dock-inner">
        <button className="dock-btn" onClick={onOpen}>
          <span>+ Anotar algo</span>
          {count > 0 && <span className="dock-count">{count}</span>}
        </button>
      </div>
    </div>
  );
}

function CaptureSheet({
  captures,
  onChange,
  onClose,
}: {
  captures: CaptureDto[];
  onChange: (c: CaptureDto[]) => void;
  onClose: () => void;
}) {
  const [text, setText] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const { listening, dictate } = useDictation(
    (transcript) => setText((prev) => (prev ? `${prev} ${transcript}` : transcript)),
    (message) => setError(message),
  );

  const save = async () => {
    if (!text.trim()) return;
    setBusy(true);
    setError(null);
    try {
      onChange(await addCapture(text.trim()));
      setText("");
    } catch (e) {
      setError(e instanceof Error ? e.message : "Error inesperado");
    } finally {
      setBusy(false);
    }
  };

  const startDictation = () => {
    setError(null);
    dictate();
  };

  return (
    <div className="sheet-backdrop" onClick={onClose}>
      <div className="sheet" onClick={(e) => e.stopPropagation()}>
        <div className="sheet-head">
          <h2 className="sheet-title">Anotar algo</h2>
          <button className="link-btn" onClick={onClose}>
            Cerrar
          </button>
        </div>

        <textarea
          rows={3}
          autoFocus
          value={text}
          placeholder="Una idea, algo que tenés que hacer, un recordatorio, lo que gastaste…"
          onChange={(e) => setText(e.target.value)}
        />

        <div className="edit-row" style={{ marginTop: 12 }}>
          <button className="accept" disabled={busy || !text.trim()} onClick={save}>
            Guardar
          </button>
          <button
            className={`mic-btn ${listening ? "is-live" : ""}`}
            onClick={startDictation}
            title="Dictar"
          >
            {listening ? "Escuchando" : "Dictar"}
          </button>
        </div>

        {error && (
          <p className="error" style={{ marginTop: 10 }}>
            {error}
          </p>
        )}

        <p className="empty-note">
          ATLAS lo clasifica solo: idea, tarea, recordatorio o gasto.
        </p>

        <CaptureList captures={captures} onDrop={(id) => removeCapture(id).then(onChange)} />
      </div>
    </div>
  );
}

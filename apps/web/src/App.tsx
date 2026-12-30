import { useCallback, useEffect, useState } from "react";
import {
  AREAS,
  AREA_LABEL,
  answerInterview,
  editGoal,
  editMinutes,
  getInterview,
  resetInterview,
  type Area,
  type AnswerInput,
  type StateDto,
} from "./api";

export default function App() {
  const [state, setState] = useState<StateDto | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    getInterview()
      .then(setState)
      .catch((e) => setError(e.message));
  }, []);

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

  if (!state) {
    return (
      <div className="app">
        <div className="core-wrap">
          <CoreOrb state="thinking" />
        </div>
        {error && <p className="error">{error}</p>}
      </div>
    );
  }

  const done = state.done;

  return (
    <div className="app">
      <header className="topbar">
        <div className="brand">
          <span className="brand-name">Atlas</span>
          <span className="brand-sub">tu mapa personal</span>
        </div>
        {done && (
          <button className="ghost-btn" onClick={restart} disabled={busy}>
            Empezar de nuevo
          </button>
        )}
      </header>

      <div className="core-wrap">
        <CoreOrb state={busy ? "thinking" : done ? "done" : "idle"} />
      </div>

      {done && state.plan && state.profile ? (
        <PlanView state={state} onRefresh={setState} />
      ) : (
        <div className="convo fade-in" key={state.answers}>
          <span className="progress">
            {state.answers === 0 ? "Primer contacto" : `Paso ${state.answers + 1}`}
          </span>
          <p className="say">{state.prompt.text}</p>
          <AnswerForm state={state} busy={busy} onAnswer={send} />
        </div>
      )}

      {error && <p className="error">{error}</p>}
    </div>
  );
}

function CoreOrb({ state }: { state: "idle" | "thinking" | "done" }) {
  return (
    <div className={`core ${state === "idle" ? "" : state}`}>
      <div className="core-orb" />
    </div>
  );
}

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
              className="chip"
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
        <div className="chips">
          {state.areas.map((area) => (
            <button
              key={area}
              className="chip"
              disabled={busy}
              onClick={() => onAnswer({ type: "area", area })}
            >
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
      <div className="chips">
        {AREAS.map((area) => (
          <button
            key={area}
            className="chip"
            aria-pressed={picked.includes(area)}
            onClick={() => toggle(area)}
          >
            {AREA_LABEL[area]}
          </button>
        ))}
      </div>
      <button
        className="primary"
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
      <button className="primary" disabled={busy || !text.trim()} onClick={submit}>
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
      <div className="chips">
        {[15, 20, 30, 45, 60, 90].map((n) => (
          <button
            key={n}
            className="chip"
            aria-pressed={minutes === n}
            onClick={() => setMinutes(n)}
          >
            {n} min
          </button>
        ))}
      </div>
      <button
        className="primary"
        disabled={busy}
        onClick={() => onAnswer({ type: "minutes", value: minutes })}
      >
        Seguir con {minutes} minutos
      </button>
    </div>
  );
}

function PlanView({
  state,
  onRefresh,
}: {
  state: StateDto;
  onRefresh: (s: StateDto) => void;
}) {
  const plan = state.plan!;
  const profile = state.profile!;
  const [editing, setEditing] = useState<Area | null>(null);
  const [draft, setDraft] = useState("");
  const [minutes, setMinutes] = useState(profile.daily_minutes);
  const [busy, setBusy] = useState(false);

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

  return (
    <div className="plan fade-in">
      <section>
        <div className="section-label">Tu día de hoy</div>
        <div className="card">
          <ol className="today-list">
            {plan.today.map((item, i) => (
              <li key={i}>{item}</li>
            ))}
          </ol>
        </div>
      </section>

      <section>
        <div className="section-label">Tus metas del año</div>
        {plan.goals.map((goal) => (
          <div className="card goal" key={goal.area}>
            <div className="goal-head">
              <span className="goal-area">{AREA_LABEL[goal.area]}</span>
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
                  className="chip"
                  disabled={busy || !draft.trim()}
                  onClick={() => saveGoal(goal.area)}
                >
                  Guardar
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
      </section>

      <section>
        <div className="section-label">Tu evolución</div>
        <div className="stats">
          <div className="stat">
            <div className="stat-value">{profile.check_in}/10</div>
            <div className="stat-label">Hoy</div>
          </div>
          <div className="stat">
            <div className="stat-value">{plan.goals.length}</div>
            <div className="stat-label">Áreas</div>
          </div>
          <div className="stat">
            <div className="stat-value">{profile.daily_minutes}</div>
            <div className="stat-label">Min/día</div>
          </div>
        </div>
        <div className="card" style={{ marginTop: 12 }}>
          <div className="edit-row">
            <input
              type="number"
              min={1}
              max={1440}
              value={minutes}
              onChange={(e) => setMinutes(Number(e.target.value))}
            />
            <button className="chip" disabled={busy} onClick={saveMinutes}>
              Cambiar minutos
            </button>
          </div>
        </div>
      </section>
    </div>
  );
}

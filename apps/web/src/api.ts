export type Area =
  | "Salud"
  | "Trabajo"
  | "Estudios"
  | "Dinero"
  | "Relaciones"
  | "Proyectos"
  | "Mente";

export const AREAS: Area[] = [
  "Salud",
  "Trabajo",
  "Estudios",
  "Dinero",
  "Relaciones",
  "Proyectos",
  "Mente",
];

export const AREA_LABEL: Record<Area, string> = {
  Salud: "Salud",
  Trabajo: "Trabajo",
  Estudios: "Estudios",
  Dinero: "Dinero",
  Relaciones: "Relaciones",
  Proyectos: "Proyectos personales",
  Mente: "Mente y emociones",
};

export type PromptKind =
  | "score"
  | "areas"
  | "goal"
  | "minutes"
  | "normal_day"
  | "priority"
  | "done";

export interface StateDto {
  prompt: { kind: PromptKind; area: Area | null; text: string };
  answers: number;
  areas: Area[];
  done: boolean;
  profile: {
    check_in: number;
    areas: Area[];
    goals: { area: Area; text: string }[];
    daily_minutes: number;
    normal_day: string;
    priority: Area;
  } | null;
  plan: {
    goals: { area: Area; text: string; first_step: string; is_priority: boolean }[];
    today: string[];
  } | null;
}

export type AnswerInput =
  | { type: "score"; value: number }
  | { type: "areas"; areas: Area[] }
  | { type: "text"; value: string }
  | { type: "minutes"; value: number }
  | { type: "area"; area: Area };

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, {
    headers: { "Content-Type": "application/json" },
    ...init,
  });
  if (!res.ok) {
    const body = await res.json().catch(() => ({ error: res.statusText }));
    throw new Error(body.error ?? "Error inesperado");
  }
  return (await res.json()) as T;
}

export const getInterview = () => request<StateDto>("/api/interview");

export const answerInterview = (answer: AnswerInput) =>
  request<StateDto>("/api/interview/answer", {
    method: "POST",
    body: JSON.stringify(answer),
  });

export const resetInterview = () =>
  request<StateDto>("/api/interview/reset", { method: "POST" });

export const editGoal = (area: Area, text: string) =>
  request<StateDto>("/api/profile/goal", {
    method: "POST",
    body: JSON.stringify({ area, text }),
  });

export const editMinutes = (minutes: number) =>
  request<StateDto>("/api/profile/minutes", {
    method: "POST",
    body: JSON.stringify({ minutes }),
  });

export type CaptureKind = "Idea" | "Tarea" | "Recordatorio" | "Gasto";

export interface CaptureDto {
  id: number;
  kind: CaptureKind;
  text: string;
  amount: number | null;
  created_at: number;
  due_date: string | null;
}

export const getCaptures = () => request<CaptureDto[]>("/api/captures");

export const getDue = (date?: string) =>
  request<CaptureDto[]>(
    date ? `/api/due?date=${encodeURIComponent(date)}` : "/api/due",
  );

export const addCapture = (text: string) =>
  request<CaptureDto[]>("/api/captures", {
    method: "POST",
    body: JSON.stringify({ text }),
  });

export const removeCapture = (id: number) =>
  request<CaptureDto[]>(`/api/captures/${id}`, { method: "DELETE" });

export interface DayItem {
  text: string;
  done: boolean;
}

export interface DayDto {
  date: string;
  items: DayItem[];
  mood: number | null;
  note: string | null;
  done_count: number;
  total: number;
  closed: boolean;
  streak: number;
}

export const getToday = () => request<DayDto>("/api/today");

export const toggleTodayItem = (index: number) =>
  request<DayDto>("/api/today/toggle", {
    method: "POST",
    body: JSON.stringify({ index }),
  });

export const setTodayMood = (mood: number) =>
  request<DayDto>("/api/today/mood", {
    method: "POST",
    body: JSON.stringify({ mood }),
  });

export const setTodayNote = (note: string) =>
  request<DayDto>("/api/today/note", {
    method: "POST",
    body: JSON.stringify({ note }),
  });

export interface CalendarDayDto {
  date: string;
  items: DayItem[];
  mood: number | null;
  note: string | null;
  done_count: number;
  total: number;
  closed: boolean;
  due: CaptureDto[];
}

export interface CalendarDto {
  month: string;
  days: CalendarDayDto[];
}

export const getCalendar = (month: string) =>
  request<CalendarDto>(`/api/calendar?month=${encodeURIComponent(month)}`);

export interface ExportDto {
  paths: string[];
  days: number;
  areas: number;
  captures: number;
}

export const exportVault = () =>
  request<ExportDto>("/api/export", { method: "POST" });

export type SearchKind = "captura" | "nota" | "meta";

export interface SearchHitDto {
  kind: SearchKind;
  text: string;
  source: string;
  created_at: number | null;
  mode: "keyword" | "semantic";
}

export interface SemanticSearchDto {
  hits: SearchHitDto[];
  semantic_ok: boolean;
  semantic_message: string | null;
}

export const searchAtlas = (q: string) =>
  request<SearchHitDto[]>(`/api/search?q=${encodeURIComponent(q)}`);

export const searchAtlasSemantic = (q: string) =>
  request<SemanticSearchDto>(
    `/api/search?q=${encodeURIComponent(q)}&mode=semantic`,
  );

export const rebuildSearchIndex = () =>
  request<{ indexed: number }>("/api/search/rebuild", { method: "POST" });

export interface AssistantSource {
  kind: string;
  source: string;
  text: string;
}

export interface AssistantReply {
  answer: string;
  sources: AssistantSource[];
}

export const askAssistant = (message: string) =>
  request<AssistantReply>("/api/assistant", {
    method: "POST",
    body: JSON.stringify({ message }),
  });

export interface ToolArgSpec {
  type: string;
  description: string;
  minimum?: number;
  maximum?: number;
  enum?: string[];
}

export interface ToolSpec {
  name: string;
  description: string;
  args: {
    type: string;
    properties: Record<string, ToolArgSpec>;
    required: string[];
  };
}

export const getTools = () => request<ToolSpec[]>("/api/tools");

export interface DatasetStatus {
  id: string;
  label: string;
  installed: boolean;
  source: string | null;
  license: string | null;
  entries: number;
}

export const getDatasets = () => request<DatasetStatus[]>("/api/datasets");

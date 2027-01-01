import type {
  BodyweightLog,
  Exercise,
  ExerciseProgressResponse,
  ExerciseType,
  ImportCounts,
  PlanItemInput,
  SectionKey,
  SessionSet,
  TodayResponse,
  WeekPlan,
  WeeklySessionCount,
  WorkoutSessionDetail,
  WorkoutSessionSummary,
  WorkoutTemplate,
} from './types';

async function request<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, {
    ...init,
    headers: {
      ...(init?.body ? { 'Content-Type': 'application/json' } : {}),
      ...init?.headers,
    },
  });
  if (!res.ok) {
    let message = `Request failed (${res.status})`;
    try {
      const err = await res.json();
      if (err?.error) message = err.error;
    } catch {
      // ignore non-JSON error
    }
    throw new Error(message);
  }
  if (res.status === 204) return undefined as T;
  return (await res.json()) as T;
}

export const api = {
  getToday: (date?: string) =>
    request<TodayResponse>(date ? `/api/today?date=${encodeURIComponent(date)}` : '/api/today'),

  // Exercises
  listExercises: (params?: { q?: string; type?: string; muscle_group?: string }) => {
    const qs = new URLSearchParams();
    if (params?.q) qs.set('q', params.q);
    if (params?.type) qs.set('type', params.type);
    if (params?.muscle_group) qs.set('muscle_group', params.muscle_group);
    const suffix = qs.toString() ? `?${qs.toString()}` : '';
    return request<Exercise[]>(`/api/exercises${suffix}`);
  },
  listMuscleGroups: () => request<string[]>('/api/exercises/muscle-groups'),
  createExercise: (body: {
    name: string;
    exercise_type: ExerciseType;
    muscle_group: string | null;
    notes: string;
  }) =>
    request<Exercise>('/api/exercises', {
      method: 'POST',
      body: JSON.stringify(body),
    }),
  updateExercise: (
    id: number,
    body: {
      name: string;
      exercise_type: ExerciseType;
      muscle_group: string | null;
      notes: string;
    },
  ) =>
    request<Exercise>(`/api/exercises/${id}`, {
      method: 'PUT',
      body: JSON.stringify(body),
    }),
  deleteExercise: (id: number) =>
    request<void>(`/api/exercises/${id}`, { method: 'DELETE' }),

  // Templates
  listTemplates: () => request<WorkoutTemplate[]>('/api/templates'),
  createTemplate: (body: { name: string; notes: string; items: PlanItemInput[] }) =>
    request<WorkoutTemplate>('/api/templates', {
      method: 'POST',
      body: JSON.stringify(body),
    }),
  updateTemplate: (id: number, body: { name: string; notes: string; items: PlanItemInput[] }) =>
    request<WorkoutTemplate>(`/api/templates/${id}`, {
      method: 'PUT',
      body: JSON.stringify(body),
    }),
  deleteTemplate: (id: number) =>
    request<void>(`/api/templates/${id}`, { method: 'DELETE' }),

  // Week Plans
  getWeekPlan: (weekStart: string, includeActuals = true) =>
    request<WeekPlan>(
      `/api/week-plans/${encodeURIComponent(weekStart)}?include_actuals=${includeActuals}`,
    ),
  saveWeekPlan: (
    weekStart: string,
    body: {
      notes: string;
      days: {
        day_of_week: number;
        label: string;
        source_template_id: number | null;
        items: PlanItemInput[];
      }[];
    },
  ) =>
    request<WeekPlan>(`/api/week-plans/${encodeURIComponent(weekStart)}`, {
      method: 'PUT',
      body: JSON.stringify(body),
    }),
  copyPreviousWeek: (
    weekStart: string,
    body: { source_week_start?: string | null; overwrite?: boolean },
  ) =>
    request<WeekPlan>(`/api/week-plans/${encodeURIComponent(weekStart)}/copy-previous`, {
      method: 'POST',
      body: JSON.stringify(body),
    }),
  applyTemplateToDay: (weekStart: string, dayOfWeek: number, templateId: number) =>
    request<WeekPlan>(
      `/api/week-plans/${encodeURIComponent(weekStart)}/days/${dayOfWeek}/apply-template`,
      {
        method: 'POST',
        body: JSON.stringify({ template_id: templateId }),
      },
    ),

  // Sessions & Sets
  listSessions: (completed?: boolean) => {
    const suffix = completed === undefined ? '' : `?completed=${completed}`;
    return request<WorkoutSessionSummary[]>(`/api/sessions${suffix}`);
  },
  startSession: (body: {
    session_date?: string;
    template_id?: number;
    freestyle?: boolean;
    title?: string;
  }) =>
    request<WorkoutSessionDetail>('/api/sessions', {
      method: 'POST',
      body: JSON.stringify(body),
    }),
  getSession: (id: number) => request<WorkoutSessionDetail>(`/api/sessions/${id}`),
  updateSession: (
    id: number,
    body: { session_date?: string; title?: string; notes?: string; completed?: boolean },
  ) =>
    request<WorkoutSessionDetail>(`/api/sessions/${id}`, {
      method: 'PATCH',
      body: JSON.stringify(body),
    }),
  deleteSession: (id: number) => request<void>(`/api/sessions/${id}`, { method: 'DELETE' }),
  addSessionExercise: (
    sessionId: number,
    body: {
      exercise_id: number;
      section: SectionKey;
      target_sets: number;
      target_value: number;
      target_added_weight?: number;
      target_rest_seconds?: number;
    },
  ) =>
    request<WorkoutSessionDetail>(`/api/sessions/${sessionId}/exercises`, {
      method: 'POST',
      body: JSON.stringify(body),
    }),
  createSet: (
    sessionId: number,
    body: {
      session_exercise_id?: number | null;
      exercise_id: number;
      section: SectionKey;
      set_number?: number;
      value_done: number;
      added_weight?: number;
      difficulty_note?: string;
      rest_seconds?: number;
      completed?: boolean;
    },
  ) =>
    request<SessionSet>(`/api/sessions/${sessionId}/sets`, {
      method: 'POST',
      body: JSON.stringify(body),
    }),
  updateSet: (
    sessionId: number,
    setId: number,
    body: {
      value_done?: number;
      added_weight?: number;
      difficulty_note?: string;
      rest_seconds?: number;
      completed?: boolean;
    },
  ) =>
    request<SessionSet>(`/api/sessions/${sessionId}/sets/${setId}`, {
      method: 'PATCH',
      body: JSON.stringify(body),
    }),
  deleteSet: (sessionId: number, setId: number) =>
    request<void>(`/api/sessions/${sessionId}/sets/${setId}`, {
      method: 'DELETE',
    }),
  finishSession: (sessionId: number, notes: string) =>
    request<WorkoutSessionDetail>(`/api/sessions/${sessionId}/finish`, {
      method: 'POST',
      body: JSON.stringify({ notes }),
    }),

  // Bodyweight
  listBodyweight: () => request<BodyweightLog[]>('/api/bodyweight'),
  upsertBodyweight: (body: { log_date: string; weight_kg: number; notes: string }) =>
    request<BodyweightLog>('/api/bodyweight', {
      method: 'POST',
      body: JSON.stringify(body),
    }),
  deleteBodyweight: (id: number) => request<void>(`/api/bodyweight/${id}`, { method: 'DELETE' }),

  // Progress
  getExerciseProgress: (exerciseId: number, section: string) =>
    request<ExerciseProgressResponse>(
      `/api/progress/exercise/${exerciseId}?section=${encodeURIComponent(section)}`,
    ),
  getWeeklyProgress: () => request<WeeklySessionCount[]>('/api/progress/weekly'),

  // Export / Import
  importJson: (bundle: unknown) =>
    request<ImportCounts>('/api/import', {
      method: 'POST',
      body: JSON.stringify(bundle),
    }),
};

export type ExerciseType = 'reps' | 'time';
export type SectionKey = 'warmup' | 'main' | 'finisher';

export const SECTIONS: { key: SectionKey; label: string; accent: string; badge: string }[] = [
  {
    key: 'warmup',
    label: 'Warmup',
    accent: 'border-l-amber-400/80',
    badge: 'bg-amber-500/15 text-amber-300 border-amber-500/30',
  },
  {
    key: 'main',
    label: 'Main',
    accent: 'border-l-emerald-400/90',
    badge: 'bg-emerald-500/15 text-emerald-300 border-emerald-500/30',
  },
  {
    key: 'finisher',
    label: 'Finisher',
    accent: 'border-l-rose-400/80',
    badge: 'bg-rose-500/15 text-rose-300 border-rose-500/30',
  },
];

export const DAY_NAMES = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'];
export const DAY_SHORT = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

export interface Exercise {
  id: number;
  name: string;
  exercise_type: ExerciseType;
  muscle_group: string | null;
  notes: string;
  created_at: string;
}

export interface TemplateItem {
  id: number;
  template_id: number;
  exercise_id: number;
  exercise_name: string;
  exercise_type: ExerciseType;
  muscle_group: string | null;
  section: SectionKey;
  target_sets: number;
  target_value: number;
  added_weight: number;
  rest_seconds: number;
  order_index: number;
}

export interface WorkoutTemplate {
  id: number;
  name: string;
  notes: string;
  created_at: string;
  updated_at: string;
  items: TemplateItem[];
}

export interface ActualSetSummary {
  set_number: number;
  value_done: number;
  added_weight: number;
  difficulty_note: string;
}

export interface ActualPerformance {
  session_id: number;
  session_date: string;
  completed: boolean;
  best_value: number;
  total_value: number;
  max_added_weight: number;
  sets: ActualSetSummary[];
}

export interface WeekPlanItem {
  id: number;
  week_plan_day_id: number;
  exercise_id: number;
  exercise_name: string;
  exercise_type: ExerciseType;
  muscle_group: string | null;
  exercise_notes: string;
  section: SectionKey;
  target_sets: number;
  target_value: number;
  added_weight: number;
  rest_seconds: number;
  order_index: number;
  last_actual?: ActualPerformance;
}

export interface WeekPlanDay {
  id: number;
  week_plan_id: number;
  day_of_week: number;
  date: string;
  label: string;
  source_template_id: number | null;
  items: WeekPlanItem[];
}

export interface SessionSet {
  id: number;
  session_id: number;
  session_exercise_id: number | null;
  exercise_id: number;
  exercise_name: string;
  exercise_type: ExerciseType;
  section: SectionKey;
  set_number: number;
  target_value: number;
  target_added_weight: number;
  target_rest_seconds: number;
  value_done: number;
  added_weight: number;
  difficulty_note: string;
  rest_seconds: number;
  completed: boolean;
  logged_at: string;
}

export interface SessionExercise {
  id: number;
  session_id: number;
  exercise_id: number;
  exercise_name: string;
  exercise_type: ExerciseType;
  section: SectionKey;
  target_sets: number;
  target_value: number;
  target_added_weight: number;
  target_rest_seconds: number;
  order_index: number;
  sets: SessionSet[];
  last_performance?: ActualPerformance;
}

export interface WorkoutSessionDetail {
  id: number;
  session_date: string;
  started_at: string;
  ended_at: string | null;
  completed: boolean;
  title: string;
  week_plan_day_id: number | null;
  source_template_id: number | null;
  notes: string;
  exercises: SessionExercise[];
  extra_sets: SessionSet[];
}

export interface WorkoutSessionSummary {
  id: number;
  session_date: string;
  started_at: string;
  ended_at: string | null;
  duration_minutes: number | null;
  completed: boolean;
  title: string;
  notes: string;
  set_count: number;
  exercise_names: string[];
}

export interface BodyweightLog {
  id: number;
  log_date: string;
  weight_kg: number;
  notes: string;
  logged_at: string;
}

export interface WeekStripDay {
  day_of_week: number;
  date: string;
  label: string;
  is_today: boolean;
  has_items: boolean;
  completed: boolean;
}

export interface TodayResponse {
  today: string;
  week_start: string;
  day_of_week: number;
  streak: number;
  total_completed_workouts: number;
  completed_today: boolean;
  active_session: WorkoutSessionDetail | null;
  planned_day: WeekPlanDay | null;
  week_days: WeekStripDay[];
  latest_bodyweight: BodyweightLog | null;
  bodyweight_diff: number | null;
  recent_bodyweights: BodyweightLog[];
  unfinished_sessions: WorkoutSessionSummary[];
}

export interface WeekPlan {
  id: number | null;
  week_start: string;
  notes: string;
  days: WeekPlanDay[];
}

export interface PlanItemInput {
  exercise_id: number;
  section: SectionKey;
  target_sets: number;
  target_value: number;
  added_weight: number;
  rest_seconds: number;
  order_index: number;
}

export interface ExerciseProgressPoint {
  session_id: number;
  session_date: string;
  best_value: number;
  total_value: number;
  avg_value: number;
  max_added_weight: number;
  set_count: number;
  sets_summary: string;
}

export interface ExerciseProgressResponse {
  exercise: Exercise;
  section: string;
  unit: string;
  all_time_pr: number | null;
  max_added_weight_pr: number | null;
  points: ExerciseProgressPoint[];
}

export interface WeeklySessionCount {
  week_start: string;
  completed_sessions: number;
  total_sets: number;
}

export interface ImportCounts {
  exercises: number;
  templates: number;
  template_items: number;
  week_plans: number;
  week_plan_days: number;
  week_plan_items: number;
  sessions: number;
  session_exercises: number;
  session_sets: number;
  bodyweight_logs: number;
}

export function unitShort(t: ExerciseType): string {
  return t === 'time' ? 's' : 'reps';
}

export function formatLastPerf(perf: ActualPerformance | undefined, exType: ExerciseType): string {
  if (!perf || perf.sets.length === 0) return 'No history yet';
  const unit = exType === 'time' ? 's' : '';
  return perf.sets
    .map((s) => {
      const extras: string[] = [];
      if (s.added_weight > 0) extras.push(`+${s.added_weight}kg`);
      if (s.difficulty_note) extras.push(s.difficulty_note);
      const base = `${s.value_done}${unit}`;
      return extras.length ? `${base} (${extras.join(', ')})` : base;
    })
    .join(', ');
}

export function formatShortDate(iso: string): string {
  const parts = iso.slice(0, 10).split('-').map(Number);
  if (parts.length !== 3 || parts.some(Number.isNaN)) return iso;
  const d = new Date(parts[0], parts[1] - 1, parts[2]);
  return d.toLocaleDateString(undefined, { month: 'short', day: 'numeric' });
}

export function formatClock(totalSeconds: number): string {
  const clamped = Math.max(0, Math.ceil(totalSeconds));
  const m = Math.floor(clamped / 60);
  const s = clamped % 60;
  return `${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
}

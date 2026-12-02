import prompt from "./planner.json";

export const PLANNER_SYSTEM = prompt.system;

export function plannerUser(goal: string): string {
  const trimmed = goal.trim();
  return trimmed ? prompt.withGoal.replace("{goal}", () => trimmed) : prompt.withoutGoal;
}

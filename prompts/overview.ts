import type { Region, TaskProfile } from "@/schemas/annotation";
import prompt from "./overview.json";

export function overviewSystem(profile: TaskProfile, goal: string): string {
  const score = profile.scored
    ? prompt.scored.replace("{label}", () => profile.scoreLabel || "quality")
    : prompt.unscored;
  return prompt.system + (goal || profile.title) + prompt.afterGoal + score
    + prompt.afterScore + profile.summaryLabel + prompt.afterHeading;
}

export function overviewUser(regions: Region[]): string {
  const labels = regions.map((r) => r.label).join(", ");
  return prompt.user.replace("{items}", () => labels || "(none detected)");
}

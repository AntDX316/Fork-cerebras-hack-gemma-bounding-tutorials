import type { Region, TaskProfile } from "@/schemas/annotation";
import p from "./coach.json";

export function coachSystem(profile: TaskProfile, goal: string): string {
  const score = profile.scored ? p.scored.replace("{label}", () => profile.scoreLabel || "quality") : p.unscored;
  return p.start + (goal || profile.title) + p.afterGoal + (profile.research ? "" : p.noResearch)
    + p.afterResearch + score + p.afterScore + (profile.sequence ? p.orderOn : p.orderOff)
    + p.afterOrder + (profile.sequence ? p.actionOn : p.actionOff) + p.end;
}

export function coachUser(region: Region, researchContext?: string): string {
  return `Item: "${region.label}" (id ${region.id}) located at box_2d ${JSON.stringify(region.box_2d)}`
    + p.userEnd + (researchContext ? p.researchPrefix + researchContext : "");
}

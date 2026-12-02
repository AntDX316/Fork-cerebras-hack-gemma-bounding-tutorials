import presets from "./presets.json";
import type { TaskProfile } from "@/schemas/annotation";

/**
 * Presets are just frozen TaskProfiles + a seed goal. They bypass the Planner
 * for demo determinism — but any freeform goal works through the Planner too.
 */
export interface Preset {
  id: string;
  label: string;
  emoji: string;
  blurb: string;
  goal: string;
  profile: TaskProfile;
}

export const PRESETS = presets as Preset[];

export function getPreset(id?: string): Preset | undefined {
  return id ? PRESETS.find((p) => p.id === id) : undefined;
}

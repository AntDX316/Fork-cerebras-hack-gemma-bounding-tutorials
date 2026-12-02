import type { TaskProfile } from "@/schemas/annotation";
import prompt from "./grounding.json";

export function groundingSystem(profile: TaskProfile): string {
  return prompt.system.replace("{target}", () => profile.targetDescription);
}

export const GROUNDING_USER = prompt.instruction;

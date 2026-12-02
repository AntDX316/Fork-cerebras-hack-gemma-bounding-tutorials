import "server-only";
import { chat, parseJson } from "@/lib/cerebras/client";
import { imageContent, textContent } from "@/lib/cerebras/content";
import { Metrics } from "@/lib/cerebras/metrics";
import { overviewSchema } from "@/schemas/overview";
import { overviewSystem, overviewUser } from "@/prompts/overview";
import type { ReasoningEffort } from "@/lib/env";
import type { Region, TaskProfile } from "@/schemas/annotation";

export interface OverviewOut {
  overallScore: number;
  summary: string[];
  tip: string;
}

/** Overview agent â€” whole-image summary + tip for the GoodPanel. */
export async function overview(
  profile: TaskProfile,
  goal: string,
  regions: Region[],
  image: string,
  metrics: Metrics,
  effort: ReasoningEffort = "low",
): Promise<OverviewOut> {
  const origin = process.env.VISUAL_COACH_HEALTH_ORIGIN;
  const token = process.env.VISUAL_COACH_NATIVE_TOKEN;
  if (origin && token) {
    const response = await fetch(new URL("/internal/overview", origin), {
      method: "POST",
      headers: { "Content-Type": "application/json", Authorization: `Bearer ${token}` },
      body: JSON.stringify({ profile, goal, regions, image, effort }),
      cache: "no-store",
    });
    if (!response.ok) throw new Error(`Overview failed (HTTP ${response.status})`);
    const result = await response.json();
    metrics.record("overview", result, result.clientIndex);
    return result.normalized;
  }
  const r = await chat({
    messages: [
      { role: "system", content: overviewSystem(profile, goal) },
      { role: "user", content: [textContent(overviewUser(regions)), imageContent(image)] },
    ],
    // BRAIN: light reasoning sharpens the whole-image summary + tip.
    // Budget covers reasoning tokens + the JSON, or content truncates.
    // (Live/webcam frames pass "none" for minimum latency.)
    reasoningEffort: effort,
    responseFormat: overviewSchema,
    maxTokens: 1200,
  });
  metrics.record("overview", r, r.clientIndex);
  if (r.normalized !== undefined) return r.normalized as OverviewOut;
  const parsed = parseJson<Partial<OverviewOut>>(r.content);
  return {
    overallScore: Number(parsed.overallScore) || 0,
    summary: Array.isArray(parsed.summary) ? parsed.summary.map(String).filter(Boolean) : [],
    tip: String(parsed.tip ?? ""),
  };
}

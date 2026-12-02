import type { Metadata } from "next";
import { SharePageContent } from "@/components/SharePageContent";
import type { ShareManifest } from "@/schemas/share";

export const runtime = "nodejs";

type SearchParams = Promise<{ d?: string; img?: string; t?: string }>;

// SSRF guard: only fetch manifests from a Vercel Blob host.
function safeBlobUrl(u: unknown): string | null {
  if (typeof u !== "string") return null;
  try {
    const url = new URL(u);
    if (url.protocol !== "https:") return null;
    if (!url.hostname.endsWith(".blob.vercel-storage.com")) return null;
    return url.toString();
  } catch {
    return null;
  }
}

async function loadManifest(d: unknown): Promise<ShareManifest | null> {
  const url = safeBlobUrl(d);
  if (!url) return null;
  try {
    // Blob URLs are immutable (unique path) — safe to cache.
    const origin = process.env.VISUAL_COACH_HEALTH_ORIGIN;
    const token = process.env.VISUAL_COACH_NATIVE_TOKEN;
    const endpoint = origin && token ? new URL("/internal/manifest", origin) : null;
    endpoint?.searchParams.set("d", url);
    const res = await fetch(endpoint ?? url, {
      cache: "force-cache",
      headers: endpoint ? { Authorization: `Bearer ${token}` } : undefined,
    });
    if (!res.ok) return null;
    const json = (await res.json()) as ShareManifest;
    if (!json || typeof json !== "object" || !json.result || !json.imageUrl) return null;
    return json;
  } catch {
    return null;
  }
}

export async function generateMetadata({
  searchParams,
}: {
  searchParams: SearchParams;
}): Promise<Metadata> {
  const sp = await searchParams;
  const manifest = await loadManifest(sp.d);
  const legacyImg =
    typeof sp.img === "string" && sp.img.startsWith("https://") ? sp.img : null;

  const title = (manifest?.title || sp.t || "Visual Coach result").slice(0, 140);
  const ogImage = manifest?.ogUrl ?? legacyImg;
  const description = "Instant on-image visual guidance, powered by Gemma 4 31B on Cerebras.";

  return {
    title: `${title} · Visual Coach`,
    description,
    openGraph: {
      title,
      description,
      images: ogImage ? [{ url: ogImage }] : [],
    },
    twitter: {
      card: "summary_large_image",
      title,
      description,
      images: ogImage ? [ogImage] : [],
    },
  };
}

export default async function SharePage({ searchParams }: { searchParams: SearchParams }) {
  const sp = await searchParams;
  const manifest = await loadManifest(sp.d);
  const legacyImg =
    typeof sp.img === "string" && sp.img.startsWith("https://") ? sp.img : null;
  const title = (manifest?.title || sp.t || "Visual Coach result").slice(0, 140);

  return <SharePageContent manifest={manifest} legacyImg={legacyImg} title={title} />;
}

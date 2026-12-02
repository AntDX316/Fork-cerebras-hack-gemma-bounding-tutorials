import { Button } from "@/components/ui/button";
import { ThemeToggle } from "@/components/theme-toggle";
import { SharedView } from "@/components/SharedView";
import type { ShareManifest } from "@/schemas/share";

export function SharePageContent({ manifest, legacyImg, title }: {
  manifest: ShareManifest | null;
  legacyImg: string | null;
  title: string;
}) {
  return (
    <main className="min-h-screen">
      <header className="border-b border-border bg-card">
        <div className="mx-auto flex max-w-[1400px] items-center justify-between px-4 py-4">
          <div>
            <h1 className="text-lg font-bold text-foreground">{title}</h1>
            <p className="text-xs text-muted-foreground">
              Shared from Visual Coach · hover the markers, scrub the steps, ask a follow-up.
            </p>
          </div>
          <div className="flex items-center gap-2">
            <ThemeToggle />
            <Button size="sm" nativeButton={false} render={<a href="/" />}>
              Try Visual Coach
            </Button>
          </div>
        </div>
      </header>

      <div className="mx-auto max-w-[1400px] px-4 py-6">
        {manifest ? (
          <SharedView
            imageUrl={manifest.imageUrl}
            manualUrl={manifest.manualUrl}
            result={manifest.result}
          />
        ) : legacyImg ? (
          // Backward-compatible static render for older share links.
          // eslint-disable-next-line @next/next/no-img-element
          <img
            src={legacyImg}
            alt={title}
            className="mx-auto w-full max-w-3xl rounded-2xl ring-1 ring-border"
          />
        ) : (
          <div className="mx-auto max-w-3xl rounded-2xl border border-dashed border-input p-10 text-center text-sm text-muted-foreground">
            This share link is missing or expired.
          </div>
        )}

        <p className="mt-6 text-center text-xs text-muted-foreground">
          Generated with Visual Coach · Gemma 4 31B on Cerebras
        </p>
      </div>
    </main>
  );
}

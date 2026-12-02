import { createRoot } from "react-dom/client";
import Home from "./app/page";
import { SharePageContent } from "./components/SharePageContent";
import { ThemeProvider } from "./components/theme-provider";
import type { ShareManifest } from "./schemas/share";
import "@fontsource-variable/roboto/wght.css";
import "@fontsource-variable/geist-mono/wght.css";
import "./app/globals.css";

interface SharedPage {
  manifest: ShareManifest | null;
  legacyImg: string | null;
  title: string;
}

const data = document.getElementById("share-data");
const share: SharedPage | null = data ? JSON.parse(data.textContent ?? "null") : null;
createRoot(document.getElementById("root")!).render(
  <ThemeProvider attribute="class" defaultTheme="light" enableSystem disableTransitionOnChange>
    {share ? <SharePageContent {...share} /> : <Home />}
  </ThemeProvider>,
);

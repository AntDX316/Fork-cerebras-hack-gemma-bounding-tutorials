import { defineConfig } from "vite";
import { fileURLToPath } from "node:url";

const backend = process.env.VISUAL_COACH_DEV_ORIGIN;

export default defineConfig({
  resolve: { alias: { "@": fileURLToPath(new URL(".", import.meta.url)) } },
  server: { proxy: backend ? { "/api/": backend } : {} },
  plugins: [{
    name: "visual-coach-share-page",
    apply: "serve",
    configureServer(server) {
      server.middlewares.use(async (req, res, next) => {
        const path = req.url ?? "/";
        if (!backend || !/^\/s\/?(?:\?|$)/.test(path)) return next();
        try {
          const page = await fetch(backend + path);
          const html = await server.transformIndexHtml(path, await page.text());
          res.writeHead(page.status, { "Content-Type": "text/html; charset=utf-8" });
          res.end(html);
        } catch (error) {
          next(error);
        }
      });
    },
  }],
});

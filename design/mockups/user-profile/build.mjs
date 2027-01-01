// Rebuilds ../user-profile.html from the real design components:
//   cd design && npm i --prefix mockups/user-profile && node mockups/user-profile/build.mjs
import tailwindcss from "@tailwindcss/vite";
import { readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "vite";

const here = dirname(fileURLToPath(import.meta.url));
const result = await build({
  root: here,
  configFile: false,
  logLevel: "error",
  esbuild: { jsx: "automatic" },
  plugins: [tailwindcss()],
  define: { "process.env.NODE_ENV": '"production"' },
  build: {
    write: false,
    assetsInlineLimit: () => true,
    cssCodeSplit: false,
    chunkSizeWarningLimit: 9000,
    rollupOptions: { input: join(here, "main.tsx"), output: { format: "iife", inlineDynamicImports: true } },
  },
});
const output = (Array.isArray(result) ? result : [result]).flatMap((r) => r.output);
const js = output.find((o) => o.type === "chunk").code.replaceAll("</script", "<\\/script");
const css = output.filter((o) => o.fileName.endsWith(".css")).map((o) => o.source).join("\n");
const page = readFileSync(join(here, "page.html"), "utf8");
writeFileSync(join(here, "../user-profile.html"), page.replace("/*css*/", () => css).replace("/*js*/", () => js));
console.log("built", Math.round((js.length + css.length) / 1024), "KB");

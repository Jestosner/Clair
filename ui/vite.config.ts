import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";

/**
 * WebView2 (Chromium) always supports WOFF2 natively, so stripping legacy WOFF1 fallbacks
 * from @fontsource saves ~425 KB inside ui/dist and the embedded desktop binary.
 */
function stripLegacyWoffFonts(): Plugin {
  return {
    name: "clair-strip-legacy-woff",
    apply: "build",
    enforce: "post",
    generateBundle(_options, bundle) {
      for (const [fileName, output] of Object.entries(bundle)) {
        if (output.type === "asset" && fileName.endsWith(".woff")) {
          delete bundle[fileName];
          continue;
        }
        if (output.type === "asset" && fileName.endsWith(".css") && typeof output.source === "string") {
          output.source = output.source
            .replace(/,\s*url\([^)]*\.woff(?:\?[^)]*)?\)\s*format\(["']woff["']\)/g, "")
            .replace(/url\([^)]*\.woff(?:\?[^)]*)?\)\s*format\(["']woff["']\)\s*,/g, "");
        }
      }
    },
  };
}

export default defineConfig({
  plugins: [react(), tailwindcss(), stripLegacyWoffFonts()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
  build: {
    outDir: "dist",
    emptyOutDir: true,
    target: "es2022",
  },
});

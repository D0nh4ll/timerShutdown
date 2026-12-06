import { defineConfig } from "vite";

export default defineConfig({
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
  },
  build: {
    outDir: "dist-web",
    emptyOutDir: true,
    target: ["es2022", "chrome105"],
  },
});

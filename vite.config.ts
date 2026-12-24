import { defineConfig } from "vite";

export default defineConfig({
  clearScreen: false,
  build: { rolldownOptions: { input: ["index.html", "ayarlar.html"] } },
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] },
  },
});

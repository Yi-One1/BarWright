import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// base 必须是相对路径：Tauri 用 tauri:// / http://tauri.localhost 加载本地资源，
// 绝对路径 /assets/... 会 404，窗口一片空白。
export default defineConfig({
  base: "./",
  plugins: [react()],
  build: {
    outDir: "dist",
    emptyOutDir: true,
    target: "chrome105",
    // 前端只有一个入口，关掉无关的产物（sourcemap / 分块）让 dist 保持是三个文件。
    sourcemap: false,
    assetsInlineLimit: 0,
    rollupOptions: {
      output: {
        manualChunks: undefined,
      },
    },
  },
});

import { defineConfig } from "vitest/config";

/*
 * 前端测试只测两件事：样式表里的字体梯度与排版预算（都读 `src/styles.css` 的文本），
 * 不跑组件渲染——组件的渲染依赖 Tauri IPC，在 Node 里拿不到数据。
 *
 * `fileParallelism: false`：两个测试文件各自读同一份 CSS 做解析，串行跑既快
 * 又不会在 Windows 上争同一个临时缓存文件（并行时偶发 EPERM，会静默少跑一个文件）。
 */
export default defineConfig({
  test: {
    include: ["tests/**/*.test.ts"],
    fileParallelism: false,
  },
});

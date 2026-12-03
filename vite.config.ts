import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

// Tauri 的 dev 服务器固定端口，方便 tauri.conf.json 里的 devUrl 指向它。
// 刻意避开脚手架默认的 1420，别的 Tauri 项目一起开会撞端口。
const PORT = 1430;

export default defineConfig({
  plugins: [react()],
  clearScreen: false,
  server: {
    port: PORT,
    strictPort: true,
    watch: { ignored: ["**/src-tauri/**"] }
  },
  build: {
    target: "chrome110",
    sourcemap: false
  }
});

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import App from "./App";
import "./styles/tokens.css";
import "./styles/base.css";
import "./styles/app.css";

// 屏蔽 WebView 自带的右键菜单（刷新 / 另存为 / 检查元素），窗口里用不到
window.addEventListener("contextmenu", (e) => e.preventDefault());

createRoot(document.getElementById("root") as HTMLElement).render(
  <StrictMode>
    <App />
  </StrictMode>
);

import { StrictMode } from "react";
import { createRoot } from "react-dom/client";

import App from "./App";

const host = document.getElementById("root");
if (host === null) {
  // 真实运行时不可能发生（模板里有 #root）；写出来是为了不引入 `!` 断言。
  throw new Error("找不到 #root 挂载点");
}

createRoot(host).render(
  <StrictMode>
    <App />
  </StrictMode>,
);

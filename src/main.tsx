import { createRoot } from "react-dom/client";
import "./styles/tokens.css";
import "./styles/index.css";

createRoot(document.getElementById("root")!).render(
  <main className="p-6">
    <h1 className="font-display text-2xl text-ink">Agent Desk</h1>
  </main>,
);

import { createRoot } from "react-dom/client";
import { createThemeController } from "./ui/theme/theme";
import { Shell } from "./ui/shell/Shell";
import "./styles/tokens.css";
import "./styles/index.css";

const themeController = createThemeController({
  storage: {
    get: (key) => localStorage.getItem(key),
    set: (key, value) => localStorage.setItem(key, value),
  },
  media: matchMedia("(prefers-color-scheme: dark)"),
  apply: (resolved) => {
    document.documentElement.dataset.theme = resolved;
  },
});

createRoot(document.getElementById("root")!).render(<Shell themeController={themeController} />);

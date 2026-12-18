import { flushSync } from "react-dom";
import { createRoot } from "react-dom/client";
import { createThemeController } from "./ui/theme/theme";
import { Shell } from "./ui/shell/Shell";
import { Skeleton } from "./ui/shell/Skeleton";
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

const root = createRoot(document.getElementById("root")!);

// The skeleton gets one frame before the app mounts; mounting (and the data it builds) is what keeps it on screen.
flushSync(() => root.render(<Skeleton />));
requestAnimationFrame(() => setTimeout(() => root.render(<Shell themeController={themeController} />)));

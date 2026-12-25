import { createLogger } from "../core/log/logger";

// simple: the web view has no file sink yet; the logger still redacts what reaches the console.
export const appLog = createLogger({ source: "ui", write: (line) => console.error(line) });

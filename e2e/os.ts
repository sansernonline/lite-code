import type { Os } from "../src/ui/shell/logic/nav";

/** The OS the app sees in this run: shortcuts use ⌘ on macOS and Ctrl elsewhere. Press keys with "ControlOrMeta+…". */
export const OS: Os = process.platform === "darwin" ? "mac" : process.platform === "win32" ? "windows" : "linux";

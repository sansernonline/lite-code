/** A record as `connection_list` returns it, made whole again with its preset or dialect defaults. */
import { connectionFromInput, connectionFromPreset } from "./connection";
import type { Connection, ConnectionStatus, DataRoute, Dialect, Preset } from "./types";

export interface ConnectionSummary {
  id: string;
  name: string;
  dialect: Dialect;
  baseUrl: string;
  presetId: string | null;
  dataRoute: DataRoute;
  status: ConnectionStatus;
  hasSecret: boolean;
  secretHint: string | null;
}

export function storedConnection(summary: ConnectionSummary, presets: readonly Preset[]): Connection {
  const { id, name, dialect, baseUrl, presetId, dataRoute, status, secretHint } = summary;
  const preset = presets.find((p) => p.id === presetId);
  const defaults = preset
    ? connectionFromPreset(name, { ...preset, baseUrl })
    : connectionFromInput(name, dialect, baseUrl);
  return { ...defaults, id, presetId, dataRoute, status, secretHint };
}

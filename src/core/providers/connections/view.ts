import { STATUS_LABEL } from "./status";
import type { Connection, DataRoute } from "./types";

export const DATA_ROUTE_LABEL: Record<DataRoute, string> = {
  direct: "ต่อตรง",
  third_party: "ตัวกลาง (OpenRouter)",
  on_device: "ในเครื่อง",
};

/** One row of the connections table (Settings — Connections). */
export function connectionRow(connection: Connection) {
  return {
    name: connection.name,
    dialect: connection.dialect,
    endpoint: connection.baseUrl,
    modelCount: connection.discoveredModelCount,
    dataPathLabel: DATA_ROUTE_LABEL[connection.dataRoute],
    statusLabel: STATUS_LABEL[connection.status],
    keyHint: connection.secretHint,
  };
}

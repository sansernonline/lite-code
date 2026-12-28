import { STATUS_LABEL } from "./status";
import type { ListedModel, ModelPlace } from "./place";
import type { Connection, DataRoute } from "./types";

export const DATA_ROUTE_LABEL: Record<DataRoute, string> = {
  direct: "ต่อตรง",
  third_party: "ตัวกลาง (OpenRouter)",
  on_device: "ในเครื่อง",
};

const PLACE_LABEL: Record<ModelPlace, string> = {
  here: DATA_ROUTE_LABEL.on_device,
  runtime: "ส่งให้ตัวรันในเครื่องนี้",
  elsewhere: "คลาวด์ (ข้อความออกนอกเครื่อง)",
  unknown: "ยืนยันไม่ได้ว่ารันในเครื่อง",
};
const PLACE_COUNT_LABEL: Record<ModelPlace, string> = {
  here: "ในเครื่อง",
  runtime: "ส่งให้ตัวรันในเครื่องนี้",
  elsewhere: "คลาวด์",
  unknown: "ยืนยันไม่ได้",
};
const PLACES = ["here", "runtime", "elsewhere", "unknown"] as const;

export const placeLabel = ({ dataRoute }: Connection, place: ModelPlace) =>
  dataRoute === "on_device" ? PLACE_LABEL[place] : DATA_ROUTE_LABEL[dataRoute];

function dataPathLabel(connection: Connection, list: readonly ListedModel[]) {
  const counts = PLACES.map((place) => ({ place, count: list.filter((m) => m.place === place).length }));
  const found = counts.filter(({ count }) => count > 0);
  if (!found.length || connection.dataRoute !== "on_device") return DATA_ROUTE_LABEL[connection.dataRoute];
  if (found.length === 1) return PLACE_LABEL[found[0].place];
  return found.map(({ place, count }) => `${PLACE_COUNT_LABEL[place]} ${count} ตัว`).join(" · ");
}

/** One row of the connections table (Settings — Connections). `list`: its models, once they are read. */
export function connectionRow(connection: Connection, list: readonly ListedModel[] = []) {
  return {
    name: connection.name,
    dialect: connection.dialect,
    endpoint: connection.baseUrl,
    modelCount: connection.discoveredModelCount,
    dataPathLabel: dataPathLabel(connection, list),
    statusLabel: STATUS_LABEL[connection.status],
    keyHint: connection.secretHint,
  };
}

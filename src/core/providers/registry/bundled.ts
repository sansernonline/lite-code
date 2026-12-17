import nameMap from "../../../config/providers/model-name-map.json";
import { createNameMap, parseNameMap } from "./name-map";

export const bundledNameMap = () => createNameMap(parseNameMap(nameMap));

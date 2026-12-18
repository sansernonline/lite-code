import { MOCK_CONNECTION } from "./mock-data";

export const ConnectionChip = () => (
  <button
    type="button"
    className="r9-cc"
    aria-label={`การเชื่อมต่อ: ${MOCK_CONNECTION.name} · ${MOCK_CONNECTION.status}`}
  >
    <span className="r9-dot" aria-hidden="true" />
    <b>{MOCK_CONNECTION.name}</b>
    <span>{MOCK_CONNECTION.status}</span>
  </button>
);

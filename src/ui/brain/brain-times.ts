/** The two times of the Mini Brain page, as the core takes them (FR-BRAIN-08, NFR-PERF-08). */
export const TIMEOUT_MS = { min: 100, max: 5000, unit: "มิลลิวินาที" };
export const IDLE_MIN = { min: 1, max: 240, unit: "นาที" };

type Range = typeof TIMEOUT_MS;

export function parseWhole(text: string, { min, max }: Range): number | null {
  const value = Number(text);
  return /^\d+$/.test(text.trim()) && value >= min && value <= max ? value : null;
}

export const rangeError = ({ min, max, unit }: Range) => `ใส่เป็นจำนวนเต็มตั้งแต่ ${min} ถึง ${max} ${unit}`;

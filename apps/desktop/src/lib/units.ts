import type { Unit } from "../types";

export const MM_PER: Record<Unit, number> = { mm: 1, cm: 10, m: 1000, in: 25.4, ft: 304.8 };

const DECIMALS: Record<Unit, number> = { mm: 0, cm: 1, m: 3, in: 2, ft: 3 };

/** Plan units expressed in the display unit; plan units are pixels until calibrated. */
export function toDisplay(value: number, mmPerUnit: number | null, unit: Unit): number {
  return mmPerUnit == null ? value : (value * mmPerUnit) / MM_PER[unit];
}

export function fromDisplay(value: number, mmPerUnit: number | null, unit: Unit): number {
  return mmPerUnit == null ? value : (value * MM_PER[unit]) / mmPerUnit;
}

export function unitLabel(mmPerUnit: number | null, unit: Unit): string {
  return mmPerUnit == null ? "px" : unit;
}

export function formatNumber(value: number, mmPerUnit: number | null, unit: Unit): string {
  const decimals = mmPerUnit == null ? 1 : DECIMALS[unit];
  return toDisplay(value, mmPerUnit, unit).toFixed(decimals);
}

export function formatLength(value: number, mmPerUnit: number | null, unit: Unit): string {
  return `${formatNumber(value, mmPerUnit, unit)} ${unitLabel(mmPerUnit, unit)}`;
}

export function formatArea(value: number, mmPerUnit: number | null, unit: Unit): string {
  if (mmPerUnit == null) return `${value.toFixed(0)} px²`;
  if (unit === "in" || unit === "ft") return `${((value * mmPerUnit ** 2) / MM_PER.ft ** 2).toFixed(2)} ft²`;
  return `${((value * mmPerUnit ** 2) / 1e6).toFixed(2)} m²`;
}

/**
 * The largest "round" real length that fits in `maxPx` screen pixels, used by
 * the graphic scale bar.
 */
export function niceScale(maxPx: number, pxPerUnit: number): { units: number; px: number } {
  const maxUnits = maxPx / pxPerUnit;
  const power = 10 ** Math.floor(Math.log10(maxUnits));
  const step = [5, 2, 1].find((s) => s * power <= maxUnits) ?? 1;
  const units = step * power;
  return { units, px: units * pxPerUnit };
}

/** Whether suggested dimensions imply one scale, within five percent. */
export function scalesAgree(dimensions: { p1: { x: number; y: number }; p2: { x: number; y: number }; stated_mm: number | null }[]): boolean {
  const scales = dimensions.map((d) => (d.stated_mm ?? 0) / Math.hypot(d.p2.x - d.p1.x, d.p2.y - d.p1.y));
  return scales.length < 2 || Math.max(...scales) <= 1.05 * Math.min(...scales);
}

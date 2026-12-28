import { describe, expect, it } from "vitest";
import { scalesAgree } from "./units";

const dimension = (length: number, stated_mm: number) => ({ p1: { x: 0, y: 0 }, p2: { x: length, y: 0 }, stated_mm });

describe("scalesAgree", () => {
  it("accepts values that imply one scale", () => {
    expect(scalesAgree([dimension(1000, 10000), dimension(500, 5050)])).toBe(true);
    expect(scalesAgree([dimension(1000, 10000)])).toBe(true);
  });
  it("flags a value with a lost digit", () => {
    expect(scalesAgree([dimension(1400, 14500), dimension(1000, 1050)])).toBe(false);
  });
});

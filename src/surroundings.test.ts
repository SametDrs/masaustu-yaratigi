import { describe, expect, test } from "vitest";
import { loudness, onlyAside, sameMonitor } from "./surroundings";

const monitor = (x: number, width: number) => ({ position: { x, y: 0 }, size: { width, height: 1080 } });

describe("sameMonitor", () => {
  test("by_its_position_and_size", () => {
    expect(sameMonitor(monitor(0, 1920), monitor(0, 1920))).toBe(true);
    expect(sameMonitor(monitor(0, 1920), monitor(1920, 1920))).toBe(false);
    expect(sameMonitor(monitor(0, 1920), monitor(0, 2560))).toBe(false);
  });
});

describe("loudness", () => {
  test("silent_when_quiet_off_or_at_zero", () => {
    expect(loudness(true, 50, false)).toBeCloseTo(0.4);
    expect(loudness(true, 50, undefined)).toBeCloseTo(0.4);
    expect([loudness(true, 50, true), loudness(false, 50, false), loudness(true, 0, false)]).toEqual([0, 0, 0]);
  });
});

describe("onlyAside", () => {
  const before = { view: { stage: "center" }, visible: true, helpers: 1 };

  test("little_ones_and_quiet_disturb_nothing", () => {
    expect(onlyAside(before, { ...before, helpers: 2 })).toBe(true);
    expect(onlyAside(before, { ...before, quiet: true })).toBe(true);
    expect(onlyAside(before, { ...before, helpers: 0, quiet: true })).toBe(true);
  });

  test("anything_else_does", () => {
    expect(onlyAside(before, { ...before })).toBe(false);
    expect(onlyAside(before, { ...before, quiet: false })).toBe(false); // missing means false
    expect(onlyAside(before, { ...before, quiet: true, visible: false })).toBe(false);
    expect(onlyAside(before, { ...before, quiet: true, view: { stage: "calm" } })).toBe(false);
  });
});

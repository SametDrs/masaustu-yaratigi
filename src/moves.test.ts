import { describe, expect, it } from "vitest";
import type { Mood } from "./mascot";
import { differs, knockMove, movesFor, peekPose, peeks, stillPeeks, swing, SWING_MAX } from "./moves";
import { targetPose, type Screen, type Stage } from "./motion";

const at = (mood: Mood, stage: Stage, visible = true, alert = 1) => ({
  visible,
  view: { agent: "claude", mood, stage, alert },
});

describe("movesFor", () => {
  it("hops with relief when an alert on screen is seen", () => {
    for (const stage of ["bubble", "center", "impatient", "flushed", "pause"] as const) {
      expect(movesFor(at("wait", stage), at("work", "calm"))).toEqual(["hop"]);
    }
  });

  it("turns its face back first when it was sulking", () => {
    expect(movesFor(at("wait", "sulk"), at("work", "calm"))).toEqual(["turn", "hop"]);
  });

  it("has no relief when the next alert starts at once or it hides", () => {
    expect(movesFor(at("wait", "center"), at("done", "bubble", true, 2))).toEqual([]);
    expect(movesFor(at("wait", "center"), at("work", "calm", false))).toEqual([]);
    expect(movesFor(at("wait", "center", false), at("work", "calm"))).toEqual([]);
  });

  it("stretches on waking and lies down into sleep", () => {
    expect(movesFor(at("sleep", "calm"), at("work", "calm"))).toEqual(["stretch"]);
    expect(movesFor(at("work", "calm"), at("sleep", "calm"))).toEqual(["lie"]);
    expect(movesFor(at("sleep", "calm"), at("sleep", "calm"))).toEqual([]);
    expect(movesFor(at("sleep", "calm", false), at("work", "calm"))).toEqual([]);
    expect(movesFor(at("work", "calm"), at("sleep", "calm", false))).toEqual([]);
  });
});

describe("differs", () => {
  it("ignores a view that changes nothing it moves by", () => {
    expect(differs(at("work", "calm"), at("work", "calm"))).toBe(false);
    expect(differs(at("work", "calm"), at("sleep", "calm"))).toBe(true);
    expect(differs(at("wait", "bubble"), at("wait", "bubble", true, 2))).toBe(true);
    expect(differs(at("work", "calm"), at("work", "calm", false))).toBe(true);
  });
});

describe("peek", () => {
  it("peeks only when an alert brings it out of hiding", () => {
    expect(peeks(at("work", "calm", false), at("wait", "bubble"))).toBe(true);
    expect(peeks(at("wait", "bubble", false), at("wait", "bubble"))).toBe(true);
    expect(peeks(at("work", "calm", false), at("work", "calm"))).toBe(false);
    expect(peeks(at("work", "calm"), at("wait", "bubble"))).toBe(false);
    expect(peeks(at("work", "calm", false), at("wait", "center"))).toBe(false);
  });

  it("stops waiting from the centre stage on, when seen and when hidden", () => {
    expect(stillPeeks(at("wait", "bubble"))).toBe(true);
    expect(stillPeeks(at("wait", "center"))).toBe(false);
    expect(stillPeeks(at("work", "calm"))).toBe(false);
    expect(stillPeeks(at("wait", "bubble", false))).toBe(false);
  });

  const screen: Screen = { height: 1000, width: 1600, left: 0, top: 0, right: 1600, bottom: 952 };

  it("shows the top 45 percent at the edge it comes from", () => {
    const out = targetPose("calm", false, screen);
    const pose = peekPose(out, screen, 0.25)!;
    const top = pose.y - pose.size * 0.75;
    expect(screen.height - top).toBeCloseTo(0.45 * pose.size * 0.75);
    expect(pose.x).toBe(out.x);
  });

  it("does the same from a side edge", () => {
    const left = peekPose(targetPose("calm", false, screen, undefined, { x: 0, y: 0.5 }), screen, 0)!;
    expect(left.x + left.size / 2).toBeCloseTo(0.45 * left.size);
    const right = peekPose(targetPose("calm", false, screen, undefined, { x: 1, y: 0.5 }), screen, 0)!;
    expect(1600 - (right.x - right.size / 2)).toBeCloseTo(0.45 * right.size);
  });
});

describe("peek from the top", () => {
  it("is left out", () => {
    const screen: Screen = { height: 1000, width: 1600, left: 0, top: 0, right: 1600, bottom: 952 };
    const out = targetPose("calm", false, screen, undefined, { x: 0.5, y: 0 });
    expect(peekPose(out, screen, 0)).toBeUndefined();
  });
});

describe("knockMove", () => {
  it("strikes only at the pause of a waiting alert", () => {
    expect(knockMove("wait", "pause", true)).toBe("strike");
    expect(knockMove("done", "pause", true)).toBe("knock");
    expect(knockMove("failed", "pause", true)).toBe("knock");
    expect(knockMove("wait", "center", true)).toBe("knock");
    expect(knockMove("wait", "pause", false)).toBe("knock");
  });
});

describe("swing", () => {
  const run = (angle: number, speed: number, ms: number) => {
    for (let t = 0; t < ms; t += 16) angle = swing(angle, speed, 16);
    return angle;
  };

  it("trails the hand, smoothed and capped", () => {
    expect(swing(0, 500, 16)).toBeGreaterThan(0);
    expect(swing(0, 500, 16)).toBeLessThan(run(0, 500, 400));
    expect(swing(0, -500, 16)).toBeLessThan(0);
    expect(run(0, 10000, 1000)).toBeCloseTo(SWING_MAX);
    expect(run(0, -10000, 1000)).toBeCloseTo(-SWING_MAX);
  });

  it("settles when the hand stops", () => {
    expect(run(SWING_MAX, 0, 1000)).toBe(0);
  });
});

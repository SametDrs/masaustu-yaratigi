import { expect, test } from "vitest";
import { customFile, pictureFor, type Picture } from "./mascot";

/** A mascot folder as the app reads it: a missing picture is answered with `work`. */
const folder = (...names: Picture[]) => async (picture: Picture) => {
  const name = [picture, "work" as const].find((n) => names.includes(n));
  return name ? { mime: "image/svg+xml", bytes: [...name].map((c) => c.charCodeAt(0)) } : null;
};
const read = async (picture: Picture, ...names: Picture[]) => {
  const file = await customFile(picture, folder(...names));
  return file && String.fromCharCode(...file.bytes);
};

test("own_angry_and_sulk_pictures_are_used", async () => {
  expect(await read("angry", "work", "wait", "angry")).toBe("angry");
  expect(await read("sulk", "wait", "sulk")).toBe("sulk");
});

test("missing_angry_or_sulk_falls_back_to_wait", async () => {
  for (const picture of ["angry", "sulk"] as const) {
    expect(await read(picture, "work", "wait")).toBe("wait");
    expect(await read(picture, "wait")).toBe("wait");
    expect(await read(picture, "work")).toBe("work");
    expect(await read(picture)).toBe(null);
  }
  expect(await read("done", "work", "wait")).toBe("work");
});

test("picture_follows_the_stage", () => {
  for (const mood of ["wait", "done"] as const) {
    expect((["calm", "bubble", "center"] as const).map((s) => pictureFor(mood, s))).toEqual([mood, mood, mood]);
    expect((["impatient", "flushed", "pause", "sulk"] as const).map((s) => pictureFor(mood, s)))
      .toEqual(["wait", "wait", "angry", "sulk"]);
  }
});

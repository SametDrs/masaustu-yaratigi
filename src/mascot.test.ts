import { expect, test } from "vitest";
import { customFile, floats, pictureFor, unpack, type Picture } from "./mascot";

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

test("own_mascot_is_never_asked_for_failed", async () => {
  const asked: Picture[] = [];
  const spy = (picture: Picture) => (asked.push(picture), folder("work", "wait", "failed")(picture));
  const file = await customFile("failed", spy);
  expect(file && String.fromCharCode(...file.bytes)).toBe("wait");
  expect(asked).toEqual(["wait"]);
  expect(await read("failed", "work")).toBe("work");
  expect(await read("failed")).toBe(null);
});

test("picture_follows_the_stage", () => {
  for (const mood of ["wait", "done", "failed"] as const) {
    expect((["calm", "bubble", "center"] as const).map((s) => pictureFor(mood, s))).toEqual([mood, mood, mood]);
    expect((["impatient", "flushed", "pause", "sulk"] as const).map((s) => pictureFor(mood, s)))
      .toEqual(["wait", "wait", "angry", "sulk"]);
  }
});

test("single_added_picture_serves_every_mood", async () => {
  // The app stores a single picture as `work`.
  for (const picture of ["sleep", "work", "wait", "done", "failed", "angry", "sulk"] as const) {
    expect(await read(picture, "work")).toBe("work");
  }
});

test("packed_picture_is_a_type_and_the_file", () => {
  const packed = (...bytes: number[]) => new Uint8Array(bytes).buffer;
  expect(unpack(packed())).toBe(null);
  expect(unpack(packed(9, 1))).toBe(null);
  expect(unpack(packed(1, 7, 8))).toEqual({ mime: "image/png", bytes: new Uint8Array([7, 8]) });
  expect(unpack(packed(0))?.mime).toBe("image/svg+xml");
  expect(unpack(packed(2))?.mime).toBe("image/webp");
});

test("only_havai_and_agy_float", () => {
  expect((["benim", "agy", "pitir", "havai", "m-0123456789abcdef"] as const).map(floats))
    .toEqual([false, true, false, true, false]);
});

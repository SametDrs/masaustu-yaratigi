import { expect, test } from "vitest";
import { knock, sample } from "./knock";

/** Records what is connected to the speakers. */
function fake() {
  const speakers = {};
  const heard = new Set<object>();
  const starts: number[] = [];
  const levels: number[] = [];
  let made = 0;
  let resumed = 0;
  const param = (set = (_: number) => {}) => ({ setValueAtTime: set, exponentialRampToValueAtTime: () => {} });
  const node = (more: object) => {
    const self = {
      connect: (to: object) => (to === speakers && heard.add(self), to),
      disconnect: () => heard.delete(self),
      ...more,
    };
    return self;
  };
  const audio = {
    currentTime: 10,
    destination: speakers,
    resume: async () => void resumed++,
    createOscillator: () => node({ frequency: param(), start: (at: number) => starts.push(at), stop: () => {} }),
    createGain: () => node({ gain: param((level) => levels.push(level)) }),
  };
  const make = () => (made++, audio as unknown as AudioContext);
  return { make, heard, starts, levels, counts: () => ({ made, resumed }) };
}

test("it_knocks_twice_at_the_level", () => {
  const { make, heard, starts, levels } = fake();
  knock(make(), 0.4);
  expect(starts).toEqual([10, 10.25]);
  expect(levels).toEqual([0.4, 0.4]);
  expect(heard.size).toBe(2);
});

test("clicks_on_the_button_do_not_stack_up", async () => {
  const { make, heard, starts, counts } = fake();
  const listen = sample(make);
  const first = listen(0.4);
  // Before the click is over.
  expect(counts()).toEqual({ made: 1, resumed: 1 });
  await Promise.all([first, listen(0.4), listen(0.4)]);
  expect(counts()).toEqual({ made: 1, resumed: 3 });
  expect(starts.length).toBe(6);
  expect(heard.size).toBe(1);
});

test("at_volume_zero_it_only_stops", async () => {
  const { make, heard, starts } = fake();
  const listen = sample(make);
  await listen(0.4);
  await listen(0);
  expect(starts.length).toBe(2);
  expect(heard.size).toBe(0);
});

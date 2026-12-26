import "./style.css";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { availableMonitors, currentMonitor, primaryMonitor } from "@tauri-apps/api/window";
import { Card } from "./card";
import { type Arrival, Crossing, LATE, PATIENCE } from "./crossing";
import { Drag, POKE_SLOP } from "./drag";
import { fliesOn, type Flight, fly, onward, Throw, thrown } from "./flight";
import { homeOn, Homes } from "./homes";
import { knock } from "./knock";
import { latest } from "./latest";
import { AWAKE_FOR, Shake, Speaker, wakeAfter } from "./lines";
import { Train } from "./train";
import { emptyBelow, floats, mascotUrl, pictureFor, type Mood } from "./mascot";
import {
  away, fall, flee, offScreen, opensChute, pace, step, stroll, strollX as strollTarget, targetPose,
  SWAY, type Pose, type Screen, type Side, type Spot, type Stage,
} from "./motion";
import { differs, knockMove, LENGTH, movesFor, peekPose, peeks, PEEK_WAIT, stillPeeks, swing, type Move } from "./moves";
import { LINGER, Pet } from "./pet";
import { cornered, HOLD_FOR, PHRASE_FOR, CALM_AFTER, Poke } from "./poke";
import { SAMPLE, Still, stillWanted, type Row } from "./sessions";
import { DEFAULTS, type Settings } from "./settings";
import {
  entered, fromDesktop, inside, Lookout, loudness, monitorAt, neighbour, onDesktop, onlyAside, pixels, sameMonitor,
  screenOf, toDesktop, type Monitor,
} from "./surroundings";

type View = { agent: "claude" | "agy"; mood: Mood; stage: Stage; text: string; question: boolean; session: string | null; alert: number };
type Payload = { view: View; visible: boolean; helpers?: number; quiet?: boolean; muted?: boolean; hint?: string | null };

const element = (id: string) => document.getElementById(id)!;
const creature = element("creature");
const image = element("image") as HTMLImageElement;
const look = element("look") as HTMLImageElement;
const flush = element("flush");
const bubble = element("bubble");
const sign = document.querySelector(".badge.alert")!;
const shot = element("shot"); // carries the one-time movements
const train = new Train(element("helpers"), element("more"));
const CHUTE = 0.9; // height of the parachute above its head, as a share of its size
const FOLD = 200; // how long the parachute fades out, as in style.css
const CARD_LEAVE = 300; // ms the pointer may be off both before the card closes
const CARD_REFRESH = 1000;
const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");

let current: Payload = {
  view: { agent: "claude", mood: "sleep", stage: "calm", text: "", question: false, session: null, alert: 0 },
  visible: true,
};
let settings: Settings = DEFAULTS;
let screen: Screen = { height: innerHeight, left: 0, top: 0, right: innerWidth, bottom: innerHeight - 48 };
let pose: Pose = targetPose("calm", false, screen);
let target: Pose = pose;
let feet = 0; // empty share below the loaded image
let strollX: number | undefined;
let strolling = false;
let strollTimer: number | undefined;
let pacing: Side | undefined;
const drag = new Drag();
const hand = new Throw(); // how fast it goes
const shake = new Shake();
const poke = new Poke();
const speaker = new Speaker();
const pet = new Pet();
let petted = false; // eyes closed, hearts rising
let petTimer: number | undefined;
let fleeing: Side | undefined;
// Let go up in the air: for how long it has been on its way down, and whether under a parachute.
let falling: { age: number; chute: boolean } | undefined;
let flight: Flight | undefined; // thrown; then it is not `falling`, and `target` does not count
let foldTimer: number | undefined; // set while the parachute still fades
let calmTimer: number | undefined;
let holdTimer: number | undefined;
let phrase = ""; // what it says when it is played with, or wakes; an alert's text comes first
let phraseTimer: number | undefined; // not set for one that only waits for the end of the flight
let spared = 0; // until then only another throw cuts the phrase off
let landing: string | undefined; // said after the phrase
let awake = false; // for a moment, out of its sleep
let wakeTimer: number | undefined; // until it wakes, then until it sleeps on
let holding: number | undefined; // the pointer that pressed the creature
// Below where it was dropped during an alert: that alert goes on there.
let anchor: { alert: number; spot: Spot } | undefined;
let frame: number | undefined;
let fading = false;
let fadeTimer: number | undefined;
let shotTimer: number | undefined;
let swapTimer: number | undefined; // the picture that changes mid-flip
let fleeFrom = 0; // where the run began; its hops count from there
let staying = false; // the walk waits for the relief to end
let peeking = false; // only its head shows
let peekTimer: number | undefined;
let swingFrame: number | undefined;
let shown = false; // the first view has arrived
let placed: Monitor | undefined; // the monitor that `screen` describes
let monitors: Monitor[] = []; // all of them
let primary: string | null | undefined; // the name of one
const crossing = new Crossing();
let crossTimer: number | undefined; // until it gives up, then until it forgets
let cursor: Spot = { x: 0, y: 0 }; // where on the desktop the hand is
let grabbed: Monitor | undefined; // where it was picked up
// Views wait until a change of screen before them is dealt with.
let queue: Promise<unknown> = Promise.resolve();
// Times each alert has knocked, so one that comes back after another stays quiet.
const knocked = new Map<number, number>();
let sentHitbox = "[null,null]";
let wanted = "";
let audio: AudioContext | undefined;
const card = new Card(pick, draw);
const still = new Still(openCard);
const homes = new Homes(({ home, screen }) => invoke("set_home", { home, screen }));
// Set while the card is open: asks again what it shows.
let listing: (() => Promise<void>) | undefined;
let listTimer: number | undefined;
let leaveTimer: number | undefined;

const mascot = () => (current.view.agent === "agy" ? "agy" : settings.mascot);
const gait = () => (floats(mascot()) ? "float" : "walk");
const arrived = () =>
  !flight && pose.x === target.x && pose.y === target.y && pose.size === target.size && pose.tilt === target.tilt;

/** Not on the ground, or on its way to another monitor. */
const airborne = () => falling !== undefined || flight !== undefined || crossing.waiting;
const underChute = () => !!(falling?.chute || flight?.chute);

/** Where it belongs now, as nobody holds it. */
const place = () =>
  targetPose(current.view.stage, current.visible, screen, strollX, settings.home, anchor?.spot);

/** What the calm creature says to someone whose agents are not linked yet. */
const hint = () => (current.visible && current.view.stage === "calm" ? current.hint : null) || "";
const words = () => current.view.text || hint() || phrase;

/** A browser's page stands in for a monitor, with a taskbar at its foot. */
function pageMonitor(): Monitor {
  const position = { x: 0, y: 0 };
  const area = (height: number) => ({
    position,
    size: { width: innerWidth * devicePixelRatio, height: height * devicePixelRatio },
  });
  return { ...area(innerHeight), scaleFactor: devicePixelRatio, workArea: area(innerHeight - 48) };
}

const here = () => placed ?? pageMonitor();

/** Learns which monitors there are. Never rejects; without an answer it knows those from before. */
async function survey() {
  if (!isTauri()) return;
  try {
    const [all, first] = await Promise.all([availableMonitors(), primaryMonitor()]);
    monitors = all;
    primary = first?.name;
  } catch (error) {
    console.error(error);
  }
}

/** The monitor the window is on. */
async function measure(): Promise<Monitor> {
  if (!isTauri()) return pageMonitor();
  const [current] = await Promise.all([currentMonitor(), survey()]);
  const monitor = current ?? (await primaryMonitor());
  if (!monitor) throw new Error("no monitor");
  return monitor;
}

// What the hand does comes first: nothing changes under a held creature but what it asked for.
const lookout = new Lookout(measure, ({ name }) => holding !== undefined && !crossing.wants(name), follow);

/** The window covers this monitor now. Into another one it walks, unless it was to be taken there;
 *  where only the taskbar or the scale changed, it goes on from where it is. */
function follow(monitor: Monitor) {
  const next = screenOf(monitor);
  const moved = placed !== undefined && !sameMonitor(placed, monitor);
  const arrival = crossing.reach(monitor.name, moved);
  // Overtaken by the hand and too late, it is as if nobody had asked.
  const stale = arrival?.how === "late" && !arrival.keep && holding === undefined;
  if (arrival && !stale) return arrive(monitor, arrival);
  const changed = JSON.stringify(next) !== JSON.stringify(screen);
  if (moved) {
    forgetCrossing();
    cutFlight(); // the spot below it is on the old screen
  }
  placed = monitor;
  screen = next;
  if (moved && shown) return enter();
  if (changed) {
    strollX = undefined; // that spot was measured on the old screen
    if (creature.hidden) pose = targetPose("calm", false, screen, undefined, settings.home);
    if (shown) retarget();
  }
  if (shown) draw(); // the page's own scale may have changed after the monitor's
}

/** Asks for the window to be taken to that monitor. Out of sight, the creature waits a moment for
 *  it. `keep`: it is to live there. */
function cross(to: Monitor, keep: boolean) {
  if (!to.name) return;
  crossing.ask(to.name, keep);
  clearTimeout(crossTimer);
  crossTimer = window.setTimeout(giveUp, PATIENCE);
  document.body.classList.add("crossing");
  void invoke("cross", { screen: to.name }).catch(console.error);
}

/** The window is on a monitor it was asked to go to. The creature goes on from the same spot of the
 *  desktop, also if that comes too late: it lives where the window is. */
function arrive(monitor: Monitor, { how, keep }: Arrival) {
  if (how === "late" && !drag.active) abandon();
  const from = here();
  const over = (spot: Spot) => fromDesktop(toDesktop(spot, from), monitor);
  placed = monitor;
  screen = screenOf(monitor);
  pose = { ...pose, ...over(pose) };
  drag.rebase(over);
  hand.rebase(over);
  shake.rebase((x) => over({ x, y: 0 }).x);
  if (flight) flight = onward(flight, from.scaleFactor, monitor.scaleFactor);
  strollX = undefined;
  sentHitbox = ""; // sent again, whatever it was
  train.reset();
  if (how === "through") return;
  endWait();
  if (swingFrame !== undefined) {
    // That leap was none of the hand's.
    stopSway();
    sway();
  }
  const spot = drag.active && drag.move(fromDesktop(cursor, monitor));
  if (spot) carry(spot);
  else goOn(keep);
}

/** The window did not come in time: the creature stays on this side. */
function giveUp() {
  const keep = crossing.giveUp();
  endWait();
  goOn(keep);
}

/** The creature is to be seen again. What was asked for and has not come yet may still come. */
function endWait() {
  document.body.classList.remove("crossing");
  clearTimeout(crossTimer);
  crossTimer = crossing.active ? window.setTimeout(() => crossing.forget(), LATE) : undefined;
}

/** Whatever monitor comes now was not asked for. */
function forgetCrossing() {
  crossing.forget();
  endWait();
}

/** Goes on where it is, after a crossing or without one. `keep`: it lives here now. */
function goOn(keep: boolean) {
  pose = inside(pose, screen);
  draw();
  if (drag.active) return;
  if (keep) {
    if (!flight) startFall();
    keepSpot();
  }
  retarget();
}

/** Ends whatever it was doing and comes in from below its home. */
function enter() {
  abandon();
  hush();
  stopFall();
  anchor = undefined; // that spot was on the old screen
  pose = target = targetPose("calm", false, screen, undefined, settings.home);
  sentHitbox = ""; // sent again, whatever it was
  train.reset();
  draw();
  retarget();
}

/** Ends whatever it was doing, but a throw or a drop, and what it says about that. */
function abandon() {
  still.leave();
  closeCard();
  stopPet();
  clearTimeout(holdTimer);
  doze();
  calmDown();
  stopShot();
  endPeek();
  clearTimeout(strollTimer);
  strollTimer = undefined;
  strolling = false;
  strollX = undefined;
  if (frame !== undefined) cancelAnimationFrame(frame);
  frame = undefined;
  pacing = undefined;
  clearTimeout(fadeTimer);
  fading = false;
  creature.classList.remove("moving", "knock", "faded");
}

/** The element's place in the window's own pixels. */
const scaled = (x: number, y: number, width: number, height: number) =>
  pixels(x, y, width, height, devicePixelRatio);

/** Above the creature, inside the work area. Gives its rectangle, if it is up. */
function placeCard() {
  if (card.element.hidden) return null;
  const { offsetWidth: width, offsetHeight: height } = card.element;
  const x = Math.min(Math.max(pose.x - width / 2, screen.left + 8), screen.right - width - 8);
  const y = Math.max(pose.y - pose.size * (1 - feet) - height, screen.top + 8);
  card.element.style.transform = `translate(${x}px, ${y}px)`;
  return scaled(x, y, width, height);
}

function sendHitbox(open: ReturnType<typeof placeCard>) {
  const rect = current.visible
    ? scaled(pose.x - pose.size / 2, pose.y - pose.size * (1 - feet), pose.size, pose.size * (1 - feet))
    : null;
  const next = JSON.stringify([rect, open]);
  if (next === sentHitbox) return;
  sentHitbox = next;
  if (isTauri()) void invoke("hitbox", { rect, card: open });
}

function draw() {
  creature.style.width = creature.style.height = `${pose.size}px`;
  creature.style.transform =
    `translate(${pose.x - pose.size / 2}px, ${pose.y - pose.size * (1 - feet)}px)`;
  creature.style.setProperty("--tilt", `${pose.tilt}deg`);
  creature.hidden = !current.visible && arrived();
  const text = words();
  if (bubble.textContent !== text) bubble.textContent = text;
  bubble.hidden = !current.visible || !text || !card.element.hidden; // the card takes its place
  if (!bubble.hidden) {
    const { offsetWidth: width, offsetHeight: height } = bubble;
    const x = Math.min(Math.max(pose.x - width / 2, screen.left + 8), screen.right - width - 8);
    const chute = underChute() || foldTimer !== undefined ? pose.size * CHUTE : 0;
    const y = Math.max(pose.y - pose.size * (1 - feet) - chute - height - 12, screen.top + 8);
    bubble.style.transform = `translate(${x}px, ${y}px)`;
  }
  sendHitbox(placeCard());
  company();
}

/** The little ones go along while it strolls, is dragged or stands; else they wait at its place. */
function company() {
  const follows =
    !away(current.view.stage) && !peeking &&
    (drag.active || strolling || airborne() || (!fleeing && pose.x === target.x && pose.y === target.y));
  train.update({
    leader: follows ? pose : targetPose("calm", true, screen, strollX, settings.home),
    follows,
    screen,
    visible: shown && current.visible,
    count: current.helpers ?? 0,
    limit: settings.helpers,
    mascot: mascot(),
    still: reducedMotion.matches,
    huddled: poke.hurt && !reducedMotion.matches,
  });
}

/** Knocks, unless it is to be quiet. */
function sound() {
  const level = loudness(settings.sound, settings.volume, current.quiet);
  if (!level) return;
  audio ??= new AudioContext();
  void audio.resume();
  knock(audio, level);
}

function rest() {
  creature.classList.remove("moving");
  strolling = false;
  if (peeking) {
    peekTimer ??= window.setTimeout(() => {
      endPeek();
      retarget();
    }, PEEK_WAIT);
    return;
  }
  const { view, visible } = current;
  const knocks = view.stage === "pause" ? 2 : 1; // once on arrival, once more with the frown
  if (visible && away(view.stage) && (knocked.get(view.alert) ?? 0) < knocks) {
    knocked.set(view.alert, knocks);
    if (knockMove(view.mood, view.stage, settings.pause) === "strike") play(["strike"]);
    else creature.classList.add("knock");
    sound();
  }
  scheduleStroll();
  if (visible && view.stage === "flushed" && !reducedMotion.matches) {
    pacing = -1;
    run();
  }
}

/** Plays them one after the other; none with reduced motion. */
function play([move, ...rest]: Move[]) {
  stopShot();
  if (!move || reducedMotion.matches) return;
  staying = move === "turn" || move === "hop";
  if (staying) {
    // It stops where it is until it has hopped.
    if (frame !== undefined) cancelAnimationFrame(frame);
    frame = undefined;
    pacing = undefined;
    strolling = false;
    creature.classList.remove("moving");
  }
  void shot.offsetWidth; // so the animation starts again
  shot.dataset.move = move;
  shotTimer = window.setTimeout(() => {
    if (rest.length && !reducedMotion.matches) return play(rest);
    if (stopShot()) retarget();
  }, LENGTH[move]);
}

function swapFace() {
  clearTimeout(swapTimer);
  swapTimer = undefined;
  void showImage().catch(console.error);
}

/** Says whether the walk was waiting for it. */
function stopShot(): boolean {
  clearTimeout(shotTimer);
  delete shot.dataset.move;
  const stayed = staying;
  staying = false;
  if (swapTimer !== undefined) swapFace();

  return stayed;
}

function endPeek(): boolean {
  const peeked = peeking;
  clearTimeout(peekTimer);
  peekTimer = undefined;
  peeking = false;
  return peeked;
}

/** While it is held, it swings by how fast the hand goes sideways. */
function sway() {
  let angle = 0;
  let x = pose.x;
  let last = performance.now();
  const tick = (now: number) => {
    const dt = now - last;
    if (dt > 0) {
      angle = swing(angle, ((pose.x - x) * 1000) / dt, dt);
      x = pose.x;
      last = now;
      creature.style.setProperty("--swing", `${angle}deg`);
    }
    swingFrame = requestAnimationFrame(tick);
  };
  swingFrame = requestAnimationFrame(tick);
}

function stopSway() {
  if (swingFrame !== undefined) cancelAnimationFrame(swingFrame);
  swingFrame = undefined;
  creature.style.removeProperty("--swing");
}

function mayStroll(): boolean {
  const { view, visible } = current;
  return visible && view.mood === "work" && view.stage === "calm" && !airborne() && !poke.active && !petted &&
    !listing && !reducedMotion.matches;
}

/** While working it wanders a little, with no frames running between trips. */
function scheduleStroll() {
  if (!mayStroll()) {
    clearTimeout(strollTimer);
    strollTimer = undefined;
    return;
  }
  strollTimer ??= window.setTimeout(() => {
    strollTimer = undefined;
    // Held, or no longer working: later, if at all.
    if (holding !== undefined || !mayStroll()) return scheduleStroll();
    strollX = strollTarget(settings.home, screen, Math.random(), settings.range);
    strolling = true;
    retarget();
  }, 6000);
}

function move() {
  if (frame !== undefined || fading) return;
  if (arrived()) {
    draw();
    rest();
    return;
  }
  creature.hidden = false;
  run();
}

function run() {
  let last = performance.now();
  const tick = (now: number) => {
    const dt = Math.max(0, now - last);
    last = now;
    if (crossing.waiting) {
      frame = requestAnimationFrame(tick);
      return;
    }
    creature.classList.toggle("moving", !pacing && !airborne());
    // Pressed in the air, it hangs there until the button is up.
    if (flight) {
      if (holding === undefined) soar(flight, dt);
    } else if (falling) {
      if (holding === undefined) {
        falling.age += Math.min(dt, 50);
        pose = fall(pose, target, falling.age, falling.chute, dt);
      }
    } else if (fleeing) {
      // Pressed, it is caught until the button is up.
      if (holding === undefined) ({ pose, side: fleeing } = flee(pose, fleeing, screen, dt, fleeFrom));
    } else if (pacing) {
      ({ pose, side: pacing } = pace(pose, pacing, screen, dt, anchor?.spot));
    } else {
      pose = (strolling ? stroll : step)(pose, target, gait(), dt);
    }
    draw();
    if (!fleeing && !pacing && arrived()) {
      frame = undefined;
      if (stopFall()) play(["drop"]);
      rest();
    } else {
      frame = requestAnimationFrame(tick);
    }
  };
  frame = requestAnimationFrame(tick);
}

/** Reduced motion: fade out, move, fade in, 300 ms in all. */
function fade() {
  if (fading) return;
  if (arrived()) return move();
  fading = true;
  creature.classList.add("faded");
  fadeTimer = window.setTimeout(() => {
    pose = target;
    draw();
    creature.classList.remove("faded");
    fading = false;
    rest();
  }, 150);
}

/** Lets it sink to the spot below; `retarget` gives that. */
function startFall() {
  if (reducedMotion.matches || pose.y >= screen.bottom) return play(["drop"]);
  falling = { age: 0, chute: opensChute(pose, screen) };
  creature.classList.add("falling");
  creature.classList.toggle("chute", falling.chute);
}

/** Lets it fly on as fast as the hand was. */
function startFlight(velocity: Spot) {
  flight = { velocity, age: 0, chute: false };
  creature.classList.add("falling");
  say(speaker.line("throw"), { flying: true });
}

/** The monitor it can fly to on that side, from where it is. */
function beside(side: "left" | "right"): Monitor | undefined {
  const middle = toDesktop({ x: pose.x, y: pose.y - pose.size / 2 }, here());
  const next = neighbour(monitors, here(), side, middle.y);
  return next?.name && !crossing.refuses(next.name) ? next : undefined;
}

/** One frame of a throw. */
function soar(from: Flight, dt: number) {
  const sides = { left: beside("left"), right: beside("right") };
  const next = fly(pose, from, screen, { left: !!sides.left, right: !!sides.right }, dt);
  pose = next.pose;
  flight = next.flight;
  creature.classList.toggle("chute", flight.chute);
  const to = next.out && sides[next.out];
  if (to) return cross(to, true);
  if (!next.landed) return;
  pose = { ...inside(pose, screen), tilt: 0 }; // the ground puts it upright
  cutFlight();
  target = place(); // not `retarget`: a poked one has to land, too
  play(["drop"]);
  if (Math.random() < 0.5) sayNext(speaker.line("land"));
}

/** Ends a throw where it is, if there is one: its place is right below. */
function cutFlight() {
  if (!flight) return;
  stopFall();
  keepSpot();
}

/** Its home is right below from now on, on this monitor, and so is the place of an alert that goes on
 *  down there. */
function keepSpot() {
  settings = { ...settings, ...homeOn(pose, screen, here().name, primary) };
  if (anchor) anchor = { ...anchor, spot: { x: pose.x, y: screen.bottom } };
  if (isTauri()) homes.save(settings);
}

/** Says whether it was in the air, thrown or on its way down. */
function stopFall(): boolean {
  const fell = airborne();
  if (underChute()) {
    clearTimeout(foldTimer);
    foldTimer = window.setTimeout(() => {
      foldTimer = undefined;
      draw();
    }, FOLD);
  }
  if (flight && phraseTimer === undefined) hush(); // it was only for the flight by now
  falling = flight = undefined;
  creature.classList.remove("falling", "chute");
  return fell;
}

/** Where it peeks from its hiding place. */
const headOut = () => peekPose(targetPose("calm", false, screen, undefined, settings.home), screen, feet);

function retarget() {
  if (drag.active) return; // the hand decides
  if (crossing.waiting) return; // `goOn` does it then
  if (poke.active) return; // it stays or flees until it has calmed down
  if (staying) return draw(); // the bubble does not wait
  pacing = undefined; // it goes on from the centre, if at all
  const head = peeking ? headOut() : undefined;
  if (!head) endPeek();
  const { view, visible } = current;
  // Before the target, which it changes.
  if (reducedMotion.matches || !fliesOn(view.stage, visible, anchor !== undefined)) cutFlight();
  target = head ?? place();
  // It sinks on only as long as it belongs right below.
  if (falling && (target.y !== screen.bottom || Math.abs(target.x - pose.x) > 2 * SWAY)) stopFall();
  if (reducedMotion.matches) fade();
  else move();
}

async function showImage() {
  const { mood, stage } = current.view;
  // Every mascot, the user's own too, has its eyes closed in the sleeping picture.
  const picture = poke.hurt ? "failed" : petted ? "sleep" : awake ? "done" : pictureFor(mood, stage);
  const key = `${mascot()}/${picture}`;
  if (key === wanted) return;
  wanted = key;
  const next = new Image();
  next.src = await mascotUrl(mascot(), picture);
  await next.decode();
  if (key !== wanted) return;
  if (reducedMotion.matches) {
    // Without movement to cover the change, the pictures fade.
    creature.classList.add("changing");
    await new Promise((resolve) => setTimeout(resolve, 150));
    if (key !== wanted) return; // the newer change ends the fade
  }
  feet = emptyBelow(next);
  image.src = next.src;
  // The same file with its `look` part shown: the glance over the shoulder.
  look.src = `${next.src}#look`;
  flush.style.maskImage = `url("${next.src}")`;
  creature.classList.remove("changing");
  draw();
}

/** Whether it may chat: an alert, the hint and a mute come first. */
const maySpeak = () => current.visible && current.view.stage === "calm" && !hint() && !current.muted;

/** `flying`: about a throw, so it stays until that is over, too. */
function say(text: string | undefined, { flying = false, time = PHRASE_FOR } = {}) {
  if (!text || !maySpeak()) return;
  if (!flying && performance.now() < spared) return;
  hush();
  phrase = text;
  if (flying) spared = performance.now() + time;
  phraseTimer = window.setTimeout(() => {
    phraseTimer = undefined;
    if (flying && flight) return; // `stopFall` ends it
    const next = landing;
    hush();
    say(next);
    draw();
  }, time);
  draw();
}

/** Says it as soon as the phrase before it has had its time. */
function sayNext(text: string) {
  if (phraseTimer === undefined) say(text);
  else landing = text;
}

function hush() {
  clearTimeout(phraseTimer);
  phraseTimer = undefined;
  phrase = "";
  spared = 0;
  landing = undefined;
}

/** Sleeps on, if it was awake, and counts anew until it wakes. The caller draws. */
function doze() {
  clearTimeout(wakeTimer);
  wakeTimer = undefined;
  if (awake) {
    awake = false;
    hush();
    void showImage().catch(console.error);
  }
  const { view, visible } = current;
  if (shown && visible && view.mood === "sleep" && view.stage === "calm") {
    wakeTimer = window.setTimeout(wake, wakeAfter(Math.random()));
  }
}

/** Whether nothing else is going on. */
const mayWake = () =>
  maySpeak() && current.view.mood === "sleep" && !current.quiet && !listing && holding === undefined && !airborne() &&
  !poke.active && !petted && !peeking && !fading && !phrase && arrived();

/** Opens its eyes and says something, for a moment. */
function wake() {
  if (!mayWake()) return doze();
  awake = true;
  void showImage().catch(console.error);
  say(speaker.line("wake"), { time: AWAKE_FOR });
  wakeTimer = window.setTimeout(() => {
    doze();
    draw();
  }, AWAKE_FOR);
}

/** Ends the series of clicks, whatever it was doing. The caller says where to go next. */
function calmDown() {
  if (!poke.active) return false;
  poke.reset();
  clearTimeout(calmTimer);
  creature.classList.remove("hurt", "squash");
  if (fleeing) {
    fleeing = undefined;
    if (frame !== undefined) cancelAnimationFrame(frame);
    frame = undefined;
    creature.classList.remove("moving");
  }
  void showImage().catch(console.error);
  company(); // the little ones spread out again
  return true;
}

/** Ends a trip where it is, under the hand. */
function halt() {
  clearTimeout(strollTimer);
  strollTimer = undefined;
  if (!strolling) return;
  strolling = false;
  strollX = pose.x;
  target = { ...pose, tilt: 0 };
}

/** Whether the card belongs on screen at all. */
function cardFits() {
  const { view, visible } = current;
  return visible && (view.stage === "calm" || view.stage === "bubble") && !hint();
}

/** The hand has rested: opens the card, unless something else is going on. */
function openCard() {
  if (listing || !cardFits() || holding !== undefined || airborne() || fleeing || poke.active || petted || peeking) return;
  // A stroll ends under the hand; any other walk goes on.
  if (!strolling && !arrived()) return;
  if (!creature.matches(":hover")) return; // it went, or the creature did
  halt();
  doze();
  const ask = latest(
    () => (isTauri() ? invoke<Row[]>("sessions") : Promise.resolve(SAMPLE)),
    (rows) => {
      if (listing !== ask) return; // for a card closed since
      if (!stillWanted(!card.element.hidden, leaveTimer !== undefined)) return;
      card.show(rows);
      draw();
    },
  );
  listing = ask;
  listTimer = window.setInterval(() => void ask().catch(console.error), CARD_REFRESH);
  void ask().catch(console.error);
  draw();
}

function closeCard() {
  keepCard();
  if (!listing) return;
  listing = undefined;
  clearInterval(listTimer);
  card.hide();
  draw();
  scheduleStroll();
}

/** The pointer is on the creature or the card. */
function keepCard() {
  clearTimeout(leaveTimer);
  leaveTimer = undefined;
}

/** The pointer has left one of them. */
function leaveCard() {
  if (listing) leaveTimer ??= window.setTimeout(closeCard, CARD_LEAVE);
}

/** A row was clicked. */
function pick(session: string) {
  if (isTauri()) void invoke("clicked", { session });
  closeCard();
}

function sessionCard() {
  creature.addEventListener("pointermove", (event) => {
    if (event.buttons || holding !== undefined) return still.leave();
    still.move(event.clientX, event.clientY);
  });
  creature.addEventListener("pointerleave", () => still.leave());
  creature.addEventListener("pointerdown", (event) => {
    still.spent(event.clientX, event.clientY);
    closeCard();
  });
  // A click on a row leaves the hand where it is.
  card.element.addEventListener("pointerdown", (event) => still.spent(event.clientX, event.clientY));
  for (const element of [creature, card.element]) {
    element.addEventListener("pointerenter", keepCard);
    element.addEventListener("pointermove", keepCard);
    element.addEventListener("pointerleave", leaveCard);
  }
}

/** A stroke of petting: it starts, or lasts a little longer. */
function stroked() {
  clearTimeout(petTimer);
  petTimer = window.setTimeout(() => {
    stopPet();
    draw();
  }, LINGER);
  if (petted) return;
  petted = true;
  creature.classList.add("petted");
  creature.classList.remove("squash");
  doze();
  hush();
  // It holds still under the hand.
  halt();
  closeCard();
  if (calmDown()) retarget(); // as after four seconds without a touch
  void showImage().catch(console.error);
  draw();
  train.hop();
}

function stopPet() {
  pet.reset();
  clearTimeout(petTimer);
  if (!petted) return;
  petted = false;
  creature.classList.remove("petted");
  void showImage().catch(console.error);
  scheduleStroll();
}

function petting() {
  creature.addEventListener("pointermove", (event) => {
    // Only a hand with no button down strokes it, and only while nothing is up.
    if (event.buttons || holding !== undefined || airborne() || !current.visible || current.view.stage !== "calm") return pet.leave();
    if (pet.move(event.clientX, performance.now())) stroked();
  });
  creature.addEventListener("pointerleave", () => pet.leave());
  creature.addEventListener("pointerdown", stopPet); // a click or a drag
}

/** A hint ends a series of clicks as an alert does, but not petting. */
function settle() {
  doze();
  hush();
  return calmDown();
}

/** An alert or hiding ends everything a poke or petting started. */
function interrupt() {
  stopPet();
  clearTimeout(holdTimer);
  return settle();
}

function waitForCalm() {
  clearTimeout(calmTimer);
  calmTimer = window.setTimeout(() => {
    if (poke.calm(performance.now()) && calmDown()) retarget();
  }, CALM_AFTER + 10);
}

/** A click while nothing is up. Says whether it is the first of its series. */
function poked(): boolean {
  landing = undefined;
  if (stopShot()) retarget(); // it walks home while it is poked
  const before = poke.hurt;
  const hit = poke.click(performance.now(), fleeing !== undefined && cornered(pose.x, screen));
  clearTimeout(strollTimer);
  strollTimer = undefined;
  if (strolling) {
    strolling = false;
    target = { ...pose, tilt: 0 }; // it stops where it is
  }
  strollX = undefined;
  waitForCalm();
  if (hit.reaction === "squash") {
    creature.classList.remove("squash");
    if (!reducedMotion.matches) {
      void creature.offsetWidth; // so the animation starts again
      creature.classList.add("squash");
    }
    return hit.first;
  }
  creature.classList.add("hurt");
  void showImage().catch(console.error);
  say(before ? hit.phrase : speaker.line("hit"));
  if (hit.reaction === "flee" || hit.reaction === "turn") {
    if (reducedMotion.matches) {
      // No running: the bubble speaks instead.
      say(poke.phrase());
    } else if (fleeing) {
      fleeing = fleeing === 1 ? -1 : 1;
    } else {
      cutFlight();
      stopFall();
      if (frame !== undefined) cancelAnimationFrame(frame);
      frame = undefined;
      clearTimeout(fadeTimer);
      fading = false;
      creature.classList.remove("faded");
      fleeing = pose.x < (screen.left + screen.right) / 2 ? 1 : -1;
      fleeFrom = pose.x;
      run();
    }
  }
  company(); // the little ones huddle
  return hit.first;
}

/** Takes the creature off its path and into the hand. */
function lift() {
  calmDown(); // a drag is no poke
  landing = undefined;
  stopShot();
  stopFall();
  endPeek();
  if (frame !== undefined) cancelAnimationFrame(frame);
  frame = undefined;
  clearTimeout(fadeTimer);
  fading = false;
  pacing = undefined;
  strolling = false;
  creature.classList.remove("moving", "knock", "faded");
  creature.classList.add("held");
  if (!reducedMotion.matches) sway();
}

/** Where the hand is, as this page sees it. */
function pointerOf(event: PointerEvent, last: Spot): Spot {
  const inWindow = { x: event.clientX * devicePixelRatio, y: event.clientY * devicePixelRatio };
  // The window may have moved without the page knowing yet.
  const others = monitors.filter(({ name }) => crossing.wants(name));
  cursor = onDesktop(inWindow, [here(), ...others], last);
  return fromDesktop(cursor, here());
}

/** Takes the creature to where the hand has it, also to another monitor. */
function carry(spot: Spot) {
  if (!crossing.waiting) {
    const over = entered(monitors, here(), cursor);
    if (over?.name && !crossing.refuses(over.name)) cross(over, true);
    else if (monitorAt([here()], cursor)) crossing.pardon();
  }
  pose = { ...pose, ...spot, tilt: 0 };
  if (crossing.waiting) return; // nobody sees it, and it may be over there
  pose = inside(pose, screen);
  draw();
}

/** Ends a press or a drag, however it ended. `keep`: its home is right below from now on. Otherwise it
 *  goes back to the monitor it was picked up on. */
function letGo(keep: boolean) {
  if (holding === undefined) return;
  const pointer = holding;
  holding = undefined;
  clearTimeout(holdTimer);
  poke.release(performance.now());
  doze();
  if (poke.active) waitForCalm();
  if (!keep) drag.cancel();
  if (isTauri()) void invoke("hold", { on: false });
  const dragged = drag.end();
  // After a plain press the click is still to come, and goes to whoever has the pointer.
  if ((dragged || !keep) && creature.hasPointerCapture(pointer)) creature.releasePointerCapture(pointer);
  if (!dragged) return lookout.settle();
  creature.classList.remove("held");
  stopSway();
  if (keep) {
    crossing.disown();
    const velocity = hand.velocity(performance.now());
    if (thrown(velocity) && !reducedMotion.matches) startFlight(velocity);
    else if (!crossing.waiting) startFall(); // else where it arrives
    const { alert, stage } = current.view;
    if (away(stage)) anchor = { alert, spot: { x: pose.x, y: screen.bottom } };
    // A throw saves its home again at its end. That may be too late for the app: without a home saved
    // it takes the window back three seconds after the hand let go.
    keepSpot();
  } else if (grabbed && (crossing.active || grabbed.name !== here().name)) {
    cross(grabbed, false);
  }
  strollX = undefined;
  retarget();
  lookout.settle(); // last, so a drop is saved for the screen it happened on
}

function dragging() {
  creature.addEventListener("pointerdown", (event) => {
    if (event.button !== 0 || !event.isPrimary || !current.visible) return;
    letGo(true); // the last ending may have been missed
    if (crossing.waiting) return; // it is not to be seen, and gone in a moment
    holding = event.pointerId;
    creature.setPointerCapture(holding);
    const pointer = pointerOf(event, toDesktop(pose, here()));
    grabbed = here();
    crossing.pardon();
    crossing.disown();
    void survey();
    drag.press(pointer, pose, poke.active ? POKE_SLOP : undefined);
    landing = undefined;
    doze();
    draw();
    hand.press();
    hand.add(pointer, performance.now());
    shake.press();
    shake.add(pointer.x, performance.now());
    poke.press(performance.now());
    holdTimer = window.setTimeout(() => {
      if (!current.visible || current.view.stage !== "calm" || hint()) return;
      const text = poke.longHold(performance.now()); // also when muted: this press is no click any more
      const wait = spared - performance.now(); // for what it says about a throw it was caught from
      if (wait > 0) holdTimer = window.setTimeout(() => say(text), wait + 10);
      else say(text);
    }, HOLD_FOR + 10);
    // From now on the app catches the mouse everywhere, or a quick move would lose the creature.
    if (isTauri()) void invoke("hold", { on: true });
  });
  creature.addEventListener("pointermove", (event) => {
    if (event.pointerId !== holding) return;
    const pointer = pointerOf(event, cursor);
    hand.add(pointer, performance.now());
    // Shaken on until it is silent, it still complains about that; but once is enough for a press.
    const shaken = shake.add(pointer.x, performance.now(), maySpeak() && !phrase);
    const lifted = drag.active;
    const spot = drag.move(pointer);
    if (!spot) return;
    if (!lifted) lift();
    carry(spot);
    if (shaken) {
      clearTimeout(holdTimer);
      say(speaker.line("shake"));
    }
  });
  for (const ending of ["pointerup", "pointercancel", "lostpointercapture"]) {
    creature.addEventListener(ending, (event) => {
      if ((event as PointerEvent).pointerId === holding) letGo(true);
    });
  }
  // The app's window never has the keyboard; there it watches Esc itself.
  addEventListener("keydown", (event) => event.key === "Escape" && letGo(false));
  addEventListener("pagehide", () => letGo(false));
}

function applySettings(next: Settings) {
  if (homes.outdated(next)) next = { ...next, home: settings.home, screen: settings.screen };
  const moved = JSON.stringify(next.home) !== JSON.stringify(settings.home);
  // The app also echoes a drop back; that changes nothing.
  const changed = JSON.stringify(next) !== JSON.stringify(settings);
  settings = next;
  creature.dataset.gait = gait();
  if (!shown) {
    if (moved) pose = targetPose("calm", false, screen, undefined, next.home);
    return;
  }
  const poked = changed && interrupt();
  if (changed) draw(); // a phrase may have ended
  void showImage().catch(console.error);
  // That home was chosen in the settings; the throw makes none, neither here nor over there.
  if (moved && flight) stopFall();
  if (moved && crossing.active && holding === undefined) {
    forgetCrossing();
    pose = inside(pose, screen);
  }
  if (moved || poked) {
    strollX = undefined;
    retarget();
  }
  company();
}

function show(payload: Payload) {
  const before = current;
  if (payload.quiet) audio = void audio?.close(); // cuts off a knock still sounding
  if (payload.muted) hush();
  // Little ones coming and going, a hint, a mute, and the sound going off, disturb nothing.
  const hinted = shown && !before.hint && !!payload.hint;
  if (shown && onlyAside(before, payload)) {
    current = payload;
    if (before.quiet || before.muted || before.hint || payload.quiet || payload.muted) doze();
    if (!cardFits()) closeCard();
    if (hinted && settle()) retarget();
    return draw();
  }
  // The first view has nothing to move from, and off the screen nobody would see it.
  const moves = shown && !drag.active && !airborne() && !offScreen(pose, screen) ? movesFor(before, payload) : [];
  const peek = shown && creature.hidden && peeks(before, payload) && !reducedMotion.matches;
  if (differs(before, payload)) stopShot();
  current = payload;
  shown = true;
  const { view } = payload;
  if (!payload.visible) letGo(false); // nobody chose this spot
  if (peek) peeking = true;
  else if (!stillPeeks(payload)) endPeek();
  if (view.stage !== "calm" || !payload.visible) interrupt();
  else if (hinted) settle();
  else doze();
  if (!cardFits()) closeCard();
  if (anchor?.alert !== view.alert || !away(view.stage)) anchor = undefined;
  if (away(view.stage)) strollX = undefined; // it returns home, not to its last stroll
  creature.dataset.mood = view.mood;
  creature.dataset.stage = view.stage;
  creature.dataset.gait = gait();
  creature.classList.toggle("nudging", view.stage !== "calm");
  if (view.stage === "calm" || view.stage === "bubble") creature.classList.remove("knock");
  if (view.stage !== "calm" || !payload.visible) {
    // A stroll still due would slow the walk there, or back.
    clearTimeout(strollTimer);
    strollTimer = undefined;
    strolling = false;
  }
  bubble.textContent = words();
  sign.textContent = view.question ? "?" : "!";
  if (moves.length) play(moves);
  // The face changes mid-flip.
  if (shot.dataset.move === "turn") swapTimer ??= window.setTimeout(swapFace, LENGTH.turn / 2);
  else swapFace();
  retarget();
  draw(); // a poked or held creature is not drawn by that
}

/** Browser only: keys 1-9, 0, s, f, q, a, m and h stand in for the backend; + and - change the number
 *  of little ones. */
function devKeys() {
  const view = (mood: Mood, stage: Stage, text = "", question = false): View => {
    const alert = current.view.alert + (stage === "calm" || stage === "bubble" ? 1 : 0);
    return { ...current.view, mood, stage, text, question, session: "dev", alert };
  };
  const keys: Record<string, () => Payload> = {
    "1": () => ({ ...current, view: view("sleep", "calm") }),
    "2": () => ({ ...current, view: view("work", "calm") }),
    "3": () => ({ ...current, view: view("wait", "bubble", "proje: onay bekliyor") }),
    "4": () => ({ ...current, view: view("wait", "center", "proje: onay bekliyor") }),
    "5": () => ({ ...current, view: view("done", "bubble", "proje bitti, 4 dk") }),
    "6": () => ({ ...current, visible: false }),
    "7": () => ({ ...current, visible: true }),
    "8": () => ({ ...current, view: view("wait", "impatient", "proje: onay bekliyor") }),
    "9": () => ({ ...current, view: view("wait", "flushed", "proje: onay bekliyor") }),
    "0": () => ({ ...current, view: view("wait", "pause", "proje: onay bekliyor") }),
    s: () => ({ ...current, view: view("wait", "sulk", "proje: onay bekliyor") }),
    f: () => ({ ...current, view: view("failed", "bubble", "proje hata verdi") }),
    q: () => ({ ...current, view: view("wait", "bubble", "proje: sana soru sordu", true) }),
    a: () => ({ ...current, view: { ...current.view, agent: current.view.agent === "claude" ? "agy" : "claude" } }),
    m: () => {
      applySettings({ ...settings, mascot: settings.mascot === "havai" ? "pitir" : "havai" });
      return current;
    },
    h: () => ({ ...current, hint: current.hint ? null : "Seni henüz duyamıyorum. Bağlamak için bana tıkla" }),
    "+": () => ({ ...current, helpers: (current.helpers ?? 0) + 1 }),
    "-": () => ({ ...current, helpers: Math.max(0, (current.helpers ?? 0) - 1) }),
  };
  document.body.classList.add("dev");
  addEventListener("keydown", (event) => {
    const payload = keys[event.key];
    if (payload) show(payload());
  });
}

async function start() {
  // The app outlives a reload and would keep the old page's rectangle.
  if (isTauri()) await invoke("hitbox", { rect: null });
  dragging();
  petting();
  sessionCard();
  creature.addEventListener("click", () => {
    if (!drag.clicks || crossing.waiting) return;
    // Holding it until it spoke is no click, unless an alert is up.
    if (poke.spoke && current.view.stage === "calm" && current.visible) return;
    if (hint()) {
      if (isTauri()) void invoke("meet");
      return; // no poke, and not for a session
    }
    if (endPeek() || stopShot()) retarget();
    const { session, stage } = current.view;
    if (stage === "calm" && current.visible) {
      if (!poked()) return; // only the first of a series goes to the session
    } else {
      if (interrupt()) retarget();
    }
    if (isTauri() && session !== null) void invoke("clicked", { session });
  });
  creature.addEventListener("animationend", (event) => {
    if (event.animationName === "knock") creature.classList.remove("knock");
    if (event.animationName === "squash") creature.classList.remove("squash");
  });
  addEventListener("resize", () => void lookout.changed());
  await lookout.measure();
  if (isTauri()) {
    await listen<Settings>("settings", (event) => applySettings(event.payload));
    // The button is up, or Esc was pressed, and this page may not know.
    await listen<boolean>("let-go", (event) => letGo(!event.payload));
    await listen("screen", () => (queue = queue.then(() => lookout.changed())));
    // The cursor left the creature and the card; the window no longer hears of it.
    await listen("left", () => {
      still.leave();
      leaveCard();
    });
    await listen<Payload>("view", (event) => {
      queue = queue.then(() => show(event.payload)).catch(console.error);
    });
    // Only now can the first state not be missed.
    await invoke("ready");
  } else {
    if (import.meta.env.DEV) devKeys();
    show(current);
  }
}

void start();

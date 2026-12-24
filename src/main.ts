import "./style.css";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { primaryMonitor } from "@tauri-apps/api/window";
import { emptyBelow, mascotUrl, pictureFor, type Agent, type Mood } from "./mascot";
import { pace, step, targetPose, type Pose, type Screen, type Side, type Stage } from "./motion";

type View = { agent: Agent; mood: Mood; stage: Stage; text: string; session: string | null; alert: number };
type Payload = { view: View; visible: boolean };

const element = (id: string) => document.getElementById(id)!;
const creature = element("creature");
const image = element("image") as HTMLImageElement;
const look = element("look") as HTMLImageElement;
const flush = element("flush");
const bubble = element("bubble");
const reducedMotion = matchMedia("(prefers-reduced-motion: reduce)");

let current: Payload = {
  view: { agent: "claude", mood: "sleep", stage: "calm", text: "", session: null, alert: 0 },
  visible: true,
};
let screen: Screen = { height: innerHeight, left: 0, top: 0, right: innerWidth, bottom: innerHeight - 48 };
let pose: Pose = targetPose("calm", false, screen);
let target: Pose = pose;
let feet = 0; // empty share below the loaded image
let strollX: number | undefined;
let strolling = false;
let strollTimer: number | undefined;
let pacing: Side | undefined;
let frame: number | undefined;
let fading = false;
// Times each alert has knocked, so one that comes back after another stays quiet.
const knocked = new Map<number, number>();
let sentHitbox = "null";
let wanted = "";
let audio: AudioContext | undefined;

const gait = () => (current.view.agent === "agy" ? "float" : "walk");
const arrived = () =>
  pose.x === target.x && pose.y === target.y && pose.size === target.size && pose.tilt === target.tilt;

async function measure() {
  if (!isTauri()) {
    screen = { height: innerHeight, left: 0, top: 0, right: innerWidth, bottom: innerHeight - 48 };
    return;
  }
  const monitor = await primaryMonitor();
  if (!monitor) return;
  const { position, size, workArea, scaleFactor } = monitor;
  const left = (workArea.position.x - position.x) / scaleFactor;
  const top = (workArea.position.y - position.y) / scaleFactor;
  screen = {
    height: size.height / scaleFactor,
    left,
    top,
    right: left + workArea.size.width / scaleFactor,
    bottom: top + workArea.size.height / scaleFactor,
  };
}

function sendHitbox() {
  const ratio = devicePixelRatio;
  const rect = current.visible
    ? {
        x: Math.round((pose.x - pose.size / 2) * ratio),
        y: Math.round((pose.y - pose.size * (1 - feet)) * ratio),
        width: Math.round(pose.size * ratio),
        height: Math.round(pose.size * (1 - feet) * ratio),
      }
    : null;
  const next = JSON.stringify(rect);
  if (next === sentHitbox) return;
  sentHitbox = next;
  if (isTauri()) void invoke("hitbox", { rect });
}

function draw() {
  creature.style.width = creature.style.height = `${pose.size}px`;
  creature.style.transform =
    `translate(${pose.x - pose.size / 2}px, ${pose.y - pose.size * (1 - feet)}px)`;
  creature.style.setProperty("--tilt", `${pose.tilt}deg`);
  creature.hidden = !current.visible && arrived();
  bubble.hidden = !current.visible || !current.view.text;
  if (!bubble.hidden) {
    const { offsetWidth: width, offsetHeight: height } = bubble;
    const x = Math.min(Math.max(pose.x - width / 2, screen.left + 8), screen.right - width - 8);
    const y = Math.max(pose.y - pose.size * (1 - feet) - height - 12, screen.top + 8);
    bubble.style.transform = `translate(${x}px, ${y}px)`;
  }
  sendHitbox();
}

/** Two short knocks on the glass. */
function knock() {
  audio ??= new AudioContext();
  void audio.resume();
  for (const delay of [0, 0.25]) {
    const at = audio.currentTime + delay;
    const tone = audio.createOscillator();
    const volume = audio.createGain();
    tone.frequency.setValueAtTime(220, at);
    tone.frequency.exponentialRampToValueAtTime(90, at + 0.15);
    volume.gain.setValueAtTime(0.4, at);
    volume.gain.exponentialRampToValueAtTime(0.001, at + 0.15);
    tone.connect(volume).connect(audio.destination);
    tone.start(at);
    tone.stop(at + 0.15);
  }
}

function rest() {
  creature.classList.remove("moving");
  strolling = false;
  const { view, visible } = current;
  const atCenter = view.stage !== "calm" && view.stage !== "bubble";
  const knocks = view.stage === "pause" ? 2 : 1; // once on arrival, once more with the frown
  if (visible && atCenter && (knocked.get(view.alert) ?? 0) < knocks) {
    knocked.set(view.alert, knocks);
    creature.classList.add("knock");
    knock();
  }
  scheduleStroll();
  if (visible && view.stage === "flushed" && !reducedMotion.matches) {
    pacing = -1;
    run();
  }
}

/** While working it wanders a little, with no frames running between trips. */
function scheduleStroll() {
  const { view, visible } = current;
  const may = visible && view.mood === "work" && view.stage === "calm" && !reducedMotion.matches;
  if (!may) {
    clearTimeout(strollTimer);
    strollTimer = undefined;
    return;
  }
  strollTimer ??= window.setTimeout(() => {
    strollTimer = undefined;
    strollX = screen.right - 96 - Math.random() * 360;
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
    creature.classList.toggle("moving", !pacing);
    if (pacing) {
      ({ pose, side: pacing } = pace(pose, pacing, screen, dt));
    } else {
      // A stroll is the same walk in slow motion.
      pose = step(pose, target, gait(), strolling ? dt / 4 : dt);
    }
    draw();
    if (!pacing && arrived()) {
      frame = undefined;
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
  setTimeout(() => {
    pose = target;
    draw();
    creature.classList.remove("faded");
    fading = false;
    rest();
  }, 150);
}

function retarget() {
  pacing = undefined; // it goes on from the centre, if at all
  target = targetPose(current.view.stage, current.visible, screen, strollX);
  if (reducedMotion.matches) fade();
  else move();
}

async function showImage() {
  const { agent, mood, stage } = current.view;
  const picture = pictureFor(mood, stage);
  const key = `${agent}/${picture}`;
  if (key === wanted) return;
  wanted = key;
  const next = new Image();
  next.src = await mascotUrl(agent, picture);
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

function show(payload: Payload) {
  current = payload;
  const { view } = payload;
  creature.dataset.mood = view.mood;
  creature.dataset.stage = view.stage;
  creature.dataset.gait = gait();
  creature.classList.toggle("nudging", view.stage !== "calm");
  if (view.stage === "calm" || view.stage === "bubble") creature.classList.remove("knock");
  if (view.stage !== "calm" || !payload.visible) strolling = false;
  bubble.textContent = view.text;
  void showImage().catch(console.error);
  retarget();
}

/** Browser only: keys 1-9, 0, s and a stand in for the backend. */
function devKeys() {
  const view = (mood: Mood, stage: Stage, text = ""): View => {
    const alert = current.view.alert + (stage === "calm" || stage === "bubble" ? 1 : 0);
    return { ...current.view, mood, stage, text, session: "dev", alert };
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
    a: () => ({ ...current, view: { ...current.view, agent: current.view.agent === "claude" ? "agy" : "claude" } }),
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
  creature.addEventListener("click", () => {
    const { session } = current.view;
    if (isTauri() && session !== null) void invoke("clicked", { session });
  });
  creature.addEventListener("animationend", (event) => {
    if (event.animationName === "knock") creature.classList.remove("knock");
  });
  addEventListener("resize", () => void measure().then(retarget));
  await measure();
  pose = targetPose("calm", false, screen);
  if (isTauri()) {
    await listen<Payload>("view", (event) => show(event.payload));
    // Only now can the first state not be missed.
    await invoke("ready");
  } else {
    if (import.meta.env.DEV) devKeys();
    show(current);
  }
}

void start();

/** What is around the creature: its monitor and whether it may be heard. It knows nothing of the
 *  page. */
type Monitor = { position: { x: number; y: number }; size: { width: number; height: number } };
type Payload = { view: object; visible: boolean; helpers?: number; quiet?: boolean };

export const sameMonitor = (a: Monitor, b: Monitor) =>
  a.position.x === b.position.x && a.position.y === b.position.y &&
  a.size.width === b.size.width && a.size.height === b.size.height;

/** How loud it knocks, from 0 (not at all). `quiet`: the microphone is in use or the screen locked. */
export const loudness = (sound: boolean, volume: number, quiet = false) =>
  sound && !quiet ? (0.8 * volume) / 100 : 0;

/** Whether only the little ones or the quiet changed, which restarts no movement. */
export const onlyAside = (before: Payload, after: Payload) =>
  before.visible === after.visible && JSON.stringify(before.view) === JSON.stringify(after.view) &&
  ((before.helpers ?? 0) !== (after.helpers ?? 0) || !!before.quiet !== !!after.quiet);

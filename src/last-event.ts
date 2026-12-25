/** Says how long ago the last event came, from whole seconds; null if there was none. */
export function lastEvent(seconds: number | null): string {
  if (seconds === null) return "Bu açılışta olay gelmedi";
  // The page asks only every few seconds, so smaller numbers would seem stuck.
  if (seconds < 10) return "Son olay az önce";
  if (seconds < 60) return `Son olay ${seconds} sn önce`;
  if (seconds < 3600) return `Son olay ${Math.floor(seconds / 60)} dk önce`;
  return `Son olay ${Math.floor(seconds / 3600)} sa önce`;
}

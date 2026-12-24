// Spike: logs Claude Code hook calls. Run with `node spikes/hook-dinle.mjs`.
import { execFile } from "node:child_process";
import { appendFile } from "node:fs/promises";
import { createServer } from "node:http";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

const HOST = "127.0.0.1";
const PORT = 47831;
const LOG = fileURLToPath(new URL("olaylar.ndjson", import.meta.url));
const run = promisify(execFile);

// PID owning the client end of a connection: its local port is our remote port.
async function pidOfPort(port) {
  const { stdout } = await run("netstat", ["-ano", "-p", "TCP"], { windowsHide: true });
  for (const line of stdout.split("\n")) {
    const [, local, remote, ...rest] = line.trim().split(/\s+/);
    const pid = Number(rest.at(-1));
    if (local === `${HOST}:${port}` && remote === `${HOST}:${PORT}` && pid > 0) return pid;
  }
  return null;
}

// The process and its parents, each flagged if it has a visible main window.
async function chainOf(pid) {
  const script = `
    $id = ${pid}; $seen = @{}
    $list = while ($id -and -not $seen[$id]) {
      $seen[$id] = $true
      $p = Get-CimInstance Win32_Process -Filter "ProcessId=$id"
      if (-not $p) { break }
      $w = (Get-Process -Id $id -ErrorAction SilentlyContinue).MainWindowHandle
      @{ pid = $id; name = $p.Name; window = [bool]($w -and $w -ne 0) }
      $id = [int]$p.ParentProcessId
    }
    ConvertTo-Json -Compress @($list)`;
  const { stdout } = await run("powershell", ["-NoProfile", "-Command", script], { windowsHide: true });
  return JSON.parse(stdout.trim() || "[]");
}

const chains = new Map(); // pid -> Promise<chain>
const printed = new Set();
const lookups = new WeakMap(); // socket -> Promise<pid>
let queue = Promise.resolve(); // keeps log lines in arrival order

async function record(time, pidPromise, text) {
  const pid = await pidPromise;
  if (pid && !chains.has(pid)) chains.set(pid, chainOf(pid).catch(() => []));
  const chain = pid ? await chains.get(pid) : [];
  let body = text;
  try {
    body = JSON.parse(text);
  } catch {
    // Not JSON: keep the raw text.
  }
  const processName = chain[0]?.name ?? null;
  await appendFile(LOG, JSON.stringify({ time, pid, processName, body }) + "\n");
  const session = String(body?.session_id ?? "-").slice(0, 8);
  console.log(`${time} ${body?.hook_event_name ?? "(bad body)"} ${body?.tool_name ?? "-"} ${session} pid=${pid ?? "?"}`);
  if (pid && !printed.has(pid)) {
    printed.add(pid);
    const window = chain.slice(1).find((p) => p.window);
    console.log(`  chain: ${chain.map((p) => `${p.name}(${p.pid})`).join(" <- ") || "not found"}`);
    console.log(`  first ancestor with a window: ${window ? `${window.name}(${window.pid})` : "none"}`);
  }
}

const server = createServer((req, res) => {
  const time = new Date().toISOString();
  const chunks = [];
  req.on("data", (chunk) => chunks.push(chunk));
  req.on("end", () => {
    res.writeHead(200, { "Content-Type": "application/json" });
    res.end("{}");
    if (req.method !== "POST" || req.url !== "/claude") return;
    const text = Buffer.concat(chunks).toString("utf8");
    const pid = lookups.get(req.socket);
    queue = queue.then(() => record(time, pid, text)).catch((error) => console.error(error.message));
  });
});

// Look the PID up as soon as the client connects, while its socket surely exists.
server.on("connection", (socket) => {
  lookups.set(socket, pidOfPort(socket.remotePort).catch(() => null));
});

server.listen(PORT, HOST, () => console.log(`listening on http://${HOST}:${PORT}/claude -> ${LOG}`));

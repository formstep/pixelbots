// `node live.mjs <command …>`: runs a command beside a Mac that's made up for it, and takes that
// down again. There's a throwaway `forged` whose bots are the fake `claude`, a factory in which one
// has answered, and the relay in workerd. All of it is on this machine, in a folder of its own that
// is its home too: nothing of your Forge, your Keychain, or Cloudflare.
//
// The command finds it by what stands in its environment as FORGE_LIVE_…, below.
//
// It needs target/debug (`cargo build --workspace --bins`) and relay/node_modules (`pnpm install
// --frozen-lockfile` in relay/).

import { spawn } from "node:child_process";
import { existsSync, mkdtempSync, rmSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";
import { SECRET, hex, passHash } from "../../../relay/src/wire.ts";

const root = join(import.meta.dirname, "../../..");
const built = join(root, "target/debug");
const wrangler = join(root, "relay/node_modules/.bin/wrangler");
const command = process.argv.slice(2);

function stop(why) {
  console.error(`live.mjs: ${why}`);
  process.exit(2);
}
if (command.length === 0) stop("say which command to run");
for (const name of ["forged", "forge", "forge-fake-claude"]) {
  if (!existsSync(join(built, name))) stop(`there's no ${name}: cargo build --workspace --bins`);
}
if (!existsSync(wrangler)) stop("the relay has no packages: pnpm install --frozen-lockfile, in relay/");

const home = mkdtempSync(join(tmpdir(), "forge-live-"));
const pass = hex(crypto.getRandomValues(new Uint8Array(SECRET)));
// Only what programs need to start: no FORGE_…, no token of yours.
const plain = { PATH: process.env.PATH, HOME: home, TMPDIR: tmpdir(), LANG: "en_US.UTF-8" };
const forge = {
  ...plain,
  FORGE_HOME: home,
  FORGE_NO_LAUNCHD: "1",
  FORGE_CLAUDE: join(built, "forge-fake-claude"),
  FORGE_LOG: "warn",
};
const started = [];

function start(program, words, options) {
  const child = spawn(program, words, { detached: true, ...options });
  child.on("error", (why) => console.error(`live.mjs: ${program}: ${why}`));
  started.push(child);
  return child;
}

function ended(child) {
  return new Promise((resolve) => {
    child.on("exit", (code) => resolve(code ?? 1));
    child.on("error", () => resolve(1));
  });
}

async function run(program, words) {
  const child = start(program, words, { env: forge, stdio: ["ignore", "ignore", "inherit"] });
  if ((await ended(child)) !== 0) throw new Error(`${words.slice(0, 2).join(" ")} failed`);
}

async function until(what, isSo) {
  for (let wait = 0; wait < 120; wait += 1) {
    if (await isSo()) return;
    await sleep(250);
  }
  throw new Error(`${what} didn't start`);
}

function freePort() {
  return new Promise((resolve, reject) => {
    const server = createServer().on("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close(() => resolve(port));
    });
  });
}

function takeDown() {
  // Each has a group of its own: wrangler starts workerd, forged its bots.
  for (const child of started.reverse()) {
    if (child.exitCode !== null || child.pid === undefined) continue;
    try {
      process.kill(-child.pid, "SIGTERM");
    } catch {
      // It has just ended.
    }
  }
}
for (const signal of ["SIGINT", "SIGTERM"]) {
  process.on(signal, () => {
    takeDown();
    rmSync(home, { recursive: true, force: true });
    process.exit(1);
  });
}

try {
  const relay = `127.0.0.1:${await freePort()}`;
  start(
    wrangler,
    ["dev", "--ip", "127.0.0.1", "--port", relay.split(":")[1], "--log-level", "error"]
      .concat(["--persist-to", join(home, "relay")])
      // Only Cloudflare has jurisdictions.
      .concat(["--var", `PASSES:${await passHash(pass)}`, "--var", "JURISDICTION:"]),
    {
      cwd: join(root, "relay"),
      stdio: ["ignore", "ignore", "inherit"],
      env: {
        ...plain,
        CI: "1",
        WRANGLER_SEND_METRICS: "false",
        WRANGLER_SEND_ERROR_REPORTS: "false",
        CLOUDFLARE_CF_FETCH_ENABLED: "false",
      },
    },
  );
  start(join(built, "forged"), [], { env: forge, stdio: ["ignore", "ignore", "inherit"] });
  await until("the relay", async () => (await fetch(`http://${relay}/v1/health`).catch(() => null))?.ok);
  await until("forged", () => existsSync(join(home, "forged.sock")));

  const cli = join(built, "forge");
  await run(cli, ["factory", "init", join(home, "acme"), "--bots", "all"]);
  await run(cli, ["say", "@developer hi"]);

  const beside = {
    ...process.env,
    FORGE_LIVE_HOME: home,
    FORGE_LIVE_BIN: built,
    FORGE_LIVE_RELAY: relay,
    FORGE_LIVE_PASS: pass,
  };
  const child = start(command[0], command.slice(1), { env: beside, stdio: "inherit" });
  process.exitCode = await ended(child);
} catch (why) {
  console.error(`live.mjs: ${why.message}`);
  process.exitCode = 1;
} finally {
  takeDown();
  await sleep(500);
  rmSync(home, { recursive: true, force: true });
}

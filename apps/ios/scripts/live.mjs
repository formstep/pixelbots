// `node live.mjs <command …>`: runs a command beside a Mac that's made up for it, and takes that
// down again. There's a throwaway `forged` whose bots are the fake `claude`, a factory in which one
// has answered, and the relay in workerd. All of it is on this machine, in a folder of its own that
// is its home too: nothing of your Forge, your Keychain, or Cloudflare.
//
// With FORGE_LIVE_RELAY=<its address> and FORGE_LIVE_PASS=<your pass> set, it goes through the relay
// you deployed instead: the throwaway Mac takes a place of its own there.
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
import { serveBots } from "./live-bot.mjs";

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
// Where its bots work, which mustn't be in Forge's own folder.
const code = mkdtempSync(join(tmpdir(), "forge-live-code-"));
const deployed = process.env.FORGE_LIVE_RELAY;
if (deployed && !process.env.FORGE_LIVE_PASS) stop("the deployed relay wants FORGE_LIVE_PASS");
const pass = deployed
  ? process.env.FORGE_LIVE_PASS
  : hex(crypto.getRandomValues(new Uint8Array(SECRET)));
// Only what programs need to start: no FORGE_…, no token of yours.
const plain = { PATH: process.env.PATH, HOME: home, TMPDIR: tmpdir(), LANG: "en_US.UTF-8" };
const forge = {
  ...plain,
  FORGE_HOME: home,
  FORGE_NO_LAUNCHD: "1",
  FORGE_CLAUDE: join(built, "forge-fake-claude"),
  FORGE_FAKE_MODEL: join(home, "bots.sock"),
  FORGE_LOG: "warn",
};
const started = [];

function start(program, words, options) {
  if (ending) throw new Error("it's being taken down");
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

// Whether there was anybody in the group to get it; 0 only asks.
function signal(group, name) {
  try {
    process.kill(-group, name);
    return true;
  } catch {
    return false;
  }
}

// Those of the groups that still run after `seconds`.
async function remaining(groups, seconds) {
  let left = groups.filter((group) => signal(group, 0));
  for (let wait = 0; left.length > 0 && wait < seconds * 10; wait += 1) {
    await sleep(100);
    left = left.filter((group) => signal(group, 0));
  }
  return left;
}

// Each has a group of its own, which may outlive its first process: wrangler starts workerd,
// forged its bots. The folder goes once nobody writes in it any more.
async function endAll() {
  const groups = started.map((child) => child.pid).filter((pid) => pid !== undefined);
  for (const group of groups.reverse()) signal(group, "SIGTERM");
  const stubborn = await remaining(groups, 5);
  for (const group of stubborn) signal(group, "SIGKILL");
  for (const group of await remaining(stubborn, 5)) console.error(`live.mjs: ${group} still runs`);
  for (const folder of [home, code]) rmSync(folder, { recursive: true, force: true });
}

let ending;
function takeDown() {
  ending ??= endAll();
  return ending;
}
for (const name of ["SIGINT", "SIGTERM"]) {
  process.on(name, async () => {
    await takeDown();
    process.exit(1);
  });
}

async function startRelay() {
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
  return relay;
}

try {
  const relay = deployed ?? (await startRelay());
  await serveBots(forge.FORGE_FAKE_MODEL);
  start(join(built, "forged"), [], { env: forge, stdio: ["ignore", "ignore", "inherit"] });
  await until("the relay", async () => (await fetch(`${deployed ? "https" : "http"}://${relay}/v1/health`).catch(() => null))?.ok);
  await until("forged", () => existsSync(join(home, "forged.sock")));

  const cli = join(built, "forge");
  await run(cli, ["factory", "init", join(home, "acme"), "--bots", "all", "--code", code]);
  await run(cli, ["say", "@backend-developer hi"]);

  const beside = {
    ...process.env,
    FORGE_LIVE_HOME: home,
    FORGE_LIVE_CODE: code,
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
  await takeDown();
}

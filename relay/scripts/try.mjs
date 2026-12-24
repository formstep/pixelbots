// `pnpm run try`: start `wrangler dev` on this Mac with a pass of its own, and let a Mac and a phone
// pass bytes through it. It's the one check that runs what wrangler makes of the relay; the tests
// run the code. No account, and no request to Cloudflare.

import { spawn } from "node:child_process";
import { setTimeout as sleep } from "node:timers/promises";
import { SECRET, hex, passHash, placeId } from "../src/wire.ts";

const PORT = 8787;
const at = `127.0.0.1:${PORT}`;
const random = (bytes) => hex(crypto.getRandomValues(new Uint8Array(bytes)));
const [pass, key, door] = [random(SECRET), random(SECRET), random(16)];

const dev = spawn(
  "pnpm",
  ["exec", "wrangler", "dev", "--ip", "127.0.0.1", "--port", `${PORT}`]
    // Only Cloudflare has jurisdictions.
    .concat(["--var", `PASSES:${await passHash(pass)}`, "--var", "JURISDICTION:"]),
  {
    detached: true,
    stdio: ["ignore", "inherit", "inherit"],
    env: {
      ...process.env,
      WRANGLER_SEND_METRICS: "false",
      WRANGLER_SEND_ERROR_REPORTS: "false",
      CLOUDFLARE_CF_FETCH_ENABLED: "false",
    },
  },
);

/** The next message or close of a socket, waited for at most 5 seconds. */
function next(socket) {
  return Promise.race([
    new Promise((resolve) => {
      socket.addEventListener("message", ({ data }) => resolve(data), { once: true });
      socket.addEventListener("close", ({ code, reason }) => resolve(`${code} ${reason}`), { once: true });
    }),
    sleep(5_000).then(() => Promise.reject(new Error("nothing came"))),
  ]);
}

function connect(side, headers) {
  const socket = new WebSocket(`ws://${at}/v1/${side}`, { headers: { "User-Agent": "forge-try/1", ...headers } });
  socket.binaryType = "arraybuffer";
  return new Promise((resolve, reject) => {
    socket.addEventListener("open", () => resolve(socket), { once: true });
    socket.addEventListener("error", () => reject(new Error(`${side} was refused`)), { once: true });
  });
}

function same(got, wanted) {
  const shown = got instanceof ArrayBuffer ? Buffer.from(got).toString("latin1") : got;
  if (shown !== wanted) throw new Error(`got ${JSON.stringify(shown)}, not ${JSON.stringify(wanted)}`);
}

async function health() {
  for (let wait = 0; wait < 60; wait += 1) {
    if (dev.exitCode !== null) break;
    const answer = await fetch(`http://${at}/v1/health`).catch(() => null);
    if (answer?.ok) return same(await answer.text(), '{"relay":1}');
    await sleep(500);
  }
  throw new Error("wrangler dev didn't start");
}

try {
  await health();
  const mac = await connect("mac", { Authorization: `Bearer ${pass}`, "Forge-Place-Key": key });
  mac.send(JSON.stringify({ t: "doors", doors: [door] }));
  // Its answer says that the doors were taken.
  let heard = next(mac);
  mac.send(Buffer.from([0, 0, 0, 9]));
  same(await heard, '{"t":"closed","ch":9}');

  heard = next(mac);
  const phone = await connect("phone", { "Forge-Place": await placeId(key), "Forge-Door": door });
  same(await heard, `{"t":"open","ch":1,"door":"${door}"}`);
  heard = next(mac);
  phone.send(Buffer.from("from the phone"));
  same(await heard, "\0\0\0\u0001from the phone");
  heard = next(phone);
  mac.send(Buffer.from("\0\0\0\u0001from the Mac"));
  same(await heard, "from the Mac");
  heard = next(phone);
  mac.close();
  same(await heard, "4404 no_mac");
  console.log("a Mac and a phone passed bytes both ways through wrangler dev");
} catch (why) {
  console.error(`${why}`);
  process.exitCode = 1;
} finally {
  // wrangler starts workerd: the group ends both.
  process.kill(-dev.pid, "SIGTERM");
}

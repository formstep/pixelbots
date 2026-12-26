// What cases.json can't say: hibernation, the relay's own failures, and what a place is told.

import { evictDurableObject, runInDurableObject } from "cloudflare:test";
import { expect, test, vi } from "vitest";
import type { Env, Place } from "../src/index.ts";
import { placeId } from "../src/wire.ts";
import { Scene, ask, settings } from "./ends.ts";
import { PASS } from "./pass.ts";

const text = (what: string) => new TextEncoder().encode(what);

async function objectOf(scene: Scene): Promise<DurableObjectStub<Place>> {
  const { PLACE } = settings();
  return PLACE.get(PLACE.idFromName(await placeId(await scene.key())));
}

/** A Mac with doors a and b open, and a phone that came in by a on channel 1. */
async function connected(name: string): Promise<Scene> {
  const scene = new Scene(name, "192.0.2.1");
  const mac = await scene.mac();
  mac.send(await scene.filled('{"t":"doors","doors":["{door:a}","{door:b}"]}'));
  await scene.settle();
  await scene.phone("phone", "a");
  expect(JSON.parse((await mac.next()) as string)).toMatchObject({ t: "open", ch: 1 });
  return scene;
}

test("the doors, the channels and their numbers hold after a hibernation", async () => {
  const scene = await connected("hibernation");
  const mac = scene.end("mac");
  await evictDurableObject(await objectOf(scene));

  scene.end("phone").send(text("awake"));
  expect(await mac.next()).toEqual(new Uint8Array([0, 0, 0, 1, ...text("awake")]));
  mac.send(new Uint8Array([0, 0, 0, 1, ...text("too")]));
  expect(await scene.end("phone").next()).toEqual(text("too"));

  await evictDurableObject(await objectOf(scene));
  const stranger = await scene.phone("stranger", "c");
  expect(await stranger.next()).toEqual({ code: 4403, word: "door" });
  await scene.phone("second", "b");
  expect(JSON.parse((await mac.next()) as string)).toEqual({ t: "open", ch: 2, door: await scene.door("b") });
});

test("a socket that was let go stays so after a hibernation, whatever it still sends", async () => {
  const scene = await connected("let go");
  const [old, phone] = [scene.end("mac"), scene.end("phone")];
  const mac = await scene.mac("new");
  expect(await old.next()).toEqual({ code: 4409, word: "replaced" });
  expect(await phone.next()).toEqual({ code: 4410, word: "again" });
  await evictDurableObject(await objectOf(scene));

  // Neither has answered the close, so both can still send.
  old.send(await scene.filled('{"t":"doors","doors":["{door:a}"]}'));
  phone.send(text("anyone?"));
  await scene.settle("new");
  const early = await scene.phone("early", "a");
  expect(await early.next()).toEqual({ code: 4404, word: "no_mac" });

  mac.send(await scene.filled('{"t":"doors","doors":["{door:b}"]}'));
  await scene.settle("new");
  old.send(await scene.filled('{"t":"doors","doors":["{door:a}"]}'));
  phone.send(text("anyone?"));
  await scene.settle("new");
  const shut = await scene.phone("shut", "a");
  expect(await shut.next()).toEqual({ code: 4403, word: "door" });
});

test("a place stores nothing", async () => {
  const scene = await connected("storage");
  scene.end("phone").send(text("hello"));
  await scene.end("mac").next();
  const stored = await runInDurableObject(await objectOf(scene), (_, state) => state.storage.list());
  expect([...stored.keys()]).toEqual([]);
});

test("a place is told the side and the door, never the pass or the place key", async () => {
  const told: Request[] = [];
  const asked: string[] = [];
  const places = {
    idFromName: (name: string) => name,
    get: () => ({
      fetch: async (url: string, init: RequestInit) => {
        told.push(new Request(url, init));
        return new Response("a place");
      },
    }),
  };
  const PLACE = { jurisdiction: (where: string) => (asked.push(where), places) };
  const on = settings({ PLACE: PLACE as unknown as Env["PLACE"], JURISDICTION: "eu" });
  const scene = new Scene("what it's told", "192.0.2.2", on);
  await scene.ask("/v1/mac", "GET", true, { Authorization: "Bearer {pass}", "Forge-Place-Key": "{key:home}" });
  await scene.ask("/v1/phone", "GET", true, { "Forge-Place": "{id:home}", "Forge-Door": "{door:a}" });

  expect(asked).toEqual(["eu", "eu"]);
  expect(told.map(({ url, headers }) => [url, Object.fromEntries(headers)])).toEqual([
    ["https://place/mac", { upgrade: "websocket" }],
    ["https://place/phone", { upgrade: "websocket", "forge-door": await scene.door("a") }],
  ]);
});

test("the relay's own failure is one word, whatever failed", async () => {
  const PLACE = {
    idFromName: () => {
      throw new Error(`it broke on ${PASS}`);
    },
  };
  const on = settings({ PLACE: PLACE as unknown as Env["PLACE"] });
  const scene = new Scene("failure", "192.0.2.3", on);
  const answer = await scene.ask("/v1/phone", "GET", true, { "Forge-Place": "{id:home}", "Forge-Door": "{door:a}" });
  expect(answer.status).toBe(500);
  expect(await answer.text()).toBe('{"error":"relay"}');

  const EACH_ADDRESS = { limit: () => Promise.reject(new Error("no answer")) };
  const uncounted = await ask("/v1/phone", { headers: { Upgrade: "websocket" } }, settings({ EACH_ADDRESS }));
  expect(uncounted.status).toBe(500);
});

/** The place fails on the next message, and on none after it. */
async function failsOnce(scene: Scene): Promise<void> {
  await runInDurableObject(await objectOf(scene), (_, state) => {
    const real = state.getWebSockets.bind(state);
    state.getWebSockets = () => {
      state.getWebSockets = real;
      throw new Error("it broke");
    };
  });
}

test("a place that fails on a phone's message closes that socket with one word, and the Mac is told", async () => {
  const scene = await connected("fails on a phone");
  await failsOnce(scene);
  scene.end("phone").send(text("hello"));
  expect(await scene.end("phone").next()).toEqual({ code: 1011, word: "relay" });
  expect(JSON.parse((await scene.end("mac").next()) as string)).toEqual({ t: "closed", ch: 1 });
  await scene.settle();
});

test("a place that fails on the Mac's message closes its socket with one word, and its phones find no Mac", async () => {
  const scene = await connected("fails on the Mac");
  await failsOnce(scene);
  scene.end("mac").send(new Uint8Array([0, 0, 0, 1, ...text("hello")]));
  expect(await scene.end("mac").next()).toEqual({ code: 1011, word: "relay" });
  expect(await scene.end("phone").next()).toEqual({ code: 4404, word: "no_mac" });
});

test("a place that goes on failing closes the socket it failed on, and throws nothing", async () => {
  const scene = await connected("keeps failing");
  await runInDurableObject(await objectOf(scene), async (place, state) => {
    const [phone] = state.getWebSockets("ch:1");
    state.getWebSockets = () => {
      throw new Error("it broke");
    };
    await place.webSocketMessage(phone!, text("hello").buffer);
  });
  expect(await scene.end("phone").next()).toEqual({ code: 1011, word: "relay" });
});

test("a count starts over after a minute", async () => {
  const scene = new Scene("a minute later", "192.0.2.4");
  const mac = await scene.mac();
  const doors = await scene.filled('{"t":"doors","doors":[]}');
  // Nothing answers them, so it's looked now and then whether they came.
  for (let n = 1; n <= 600; n += 1) {
    mac.send(doors);
    if (n % 100 === 0) await scene.settle();
  }
  const now = Date.now();
  const clock = vi.spyOn(Date, "now").mockReturnValue(now + 60_000);
  try {
    mac.send(doors);
    await scene.settle();
  } finally {
    clock.mockRestore();
  }
});

test("without the rate limit binding, which workerd may not have, nothing is counted", async () => {
  const on = settings({ EACH_ADDRESS: undefined });
  for (let n = 0; n < 40; n += 1) {
    const answer = await ask("/v1/phone", { headers: { Upgrade: "websocket" } }, on);
    expect(answer.status).toBe(400);
  }
});

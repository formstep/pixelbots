// The wire's cases (cases.json says how to read them), against the real code inside workerd.

import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import { placeId } from "../src/wire.ts";
import { type Got, Scene, cases, frame, settings } from "./ends.ts";

type Step = {
  ask?: string;
  method?: string;
  upgrade?: boolean;
  headers?: Record<string, string>;
  status?: number;
  body?: unknown;
  mac?: string;
  phone?: string;
  door?: string;
  place?: string;
  from?: string;
  at?: string;
  say?: unknown;
  text?: string;
  ch?: number;
  bytes?: string;
  size?: number;
  raw?: string;
  times?: number;
  closed?: string;
  code?: number;
  word?: string;
  leave?: string;
  settle?: string;
};

/** The bytes a step names, with their channel if it gives one; null if it names none. */
function bytesOf({ bytes, size, raw, ch }: Step): Uint8Array | null {
  if (raw !== undefined) return new Uint8Array((raw.match(/../g) ?? []).map((byte) => Number.parseInt(byte, 16)));
  if (bytes === undefined && size === undefined) return null;
  const piece = bytes === undefined ? new Uint8Array(size as number).fill(0x5a) : new TextEncoder().encode(bytes);
  return ch === undefined ? piece : frame(ch, piece);
}

async function take(scene: Scene, step: Step): Promise<void> {
  const { ask, mac, phone, from, at, closed, leave, settle, place } = step;
  if (ask !== undefined) {
    const answer = await scene.ask(ask, step.method ?? "GET", step.upgrade ?? false, step.headers ?? {});
    expect({ status: answer.status, body: await answer.json() }).toEqual({ status: step.status, body: step.body });
  } else if (mac !== undefined) {
    await scene.mac(mac, place);
  } else if (phone !== undefined) {
    await scene.phone(phone, step.door as string, place);
  } else if (from !== undefined) {
    const text = step.say === undefined ? step.text : JSON.stringify(step.say);
    const what = text === undefined ? bytesOf(step) : await scene.filled(text);
    if (what === null) throw new Error("it sends nothing");
    scene.end(from).send(what);
  } else if (at !== undefined) {
    const got = await scene.end(at).next();
    if (step.say !== undefined) {
      expect(typeof got, `text at ${at}, not ${shown(got)}`).toBe("string");
      expect(JSON.parse(got as string)).toEqual(JSON.parse(await scene.filled(JSON.stringify(step.say))));
    } else {
      expect(shown(got)).toEqual(shown(bytesOf(step) as Uint8Array));
    }
  } else if (closed !== undefined) {
    expect(await scene.end(closed).next()).toEqual({ code: step.code, word: step.word });
  } else if (leave !== undefined) {
    scene.end(leave).leave();
  } else if (settle !== undefined) {
    await scene.settle(settle);
  } else {
    throw new Error("a step that says nothing");
  }
}

/** Bytes as text: comparing two arrays of 65,536 numbers is slow, and says little. */
function shown(got: Got): unknown {
  return got instanceof Uint8Array ? `bytes ${new TextDecoder("latin1").decode(got)}` : got;
}

test("a place's id is made from its key as the spec says", async () => {
  expect(await placeId(cases.vector.key)).toBe(cases.vector.id);
});

describe("the wire", () => {
  // The relay counts by the minute, and 12,000 messages may take a busy Mac longer than one: a case
  // is over in the minute it began. That a count starts over after one is in place.test.ts.
  beforeEach(() => {
    vi.spyOn(Date, "now").mockReturnValue(Date.now());
  });
  afterEach(() => {
    vi.restoreAllMocks();
  });

  for (const [i, { name, steps, ...marks }] of (cases.cases as { name: string; steps: Step[] }[]).entries()) {
    const { only, passes } = marks as { only?: string; passes?: string };
    test.skipIf(only === "testkit")(name, async () => {
      const on = passes === "none" ? settings({ PASSES: "" }) : settings();
      const scene = new Scene(name, `198.51.100.${i}`, on);
      for (const [n, step] of steps.entries()) {
        for (let time = 0; time < (step.times ?? 1); time += 1) {
          await take(scene, step).catch((why: unknown) => {
            throw new Error(`step ${n + 1}, ${JSON.stringify(step)}: ${why}`);
          });
        }
      }
    });
  }
});

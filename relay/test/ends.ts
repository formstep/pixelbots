// Macs and phones for the tests: the requests they make, and a socket whose messages wait in line.

import { env } from "cloudflare:workers";
import { expect } from "vitest";
import relay, { type Env } from "../src/index.ts";
import { hex, placeId, sha256 } from "../src/wire.ts";
import cases from "./cases.json";
import { PASS } from "./pass.ts";

const PATIENCE = 5_000;

export type Got = string | Uint8Array | { code: number; word: string };

/** The relay as wrangler.jsonc sets it up, changed by `changes`. */
export function settings(changes: Partial<Env> = {}): Env {
  return { ...(env as unknown as Env), ...changes };
}

export function ask(path: string, init: RequestInit, on: Env = settings()): Promise<Response> {
  return relay.fetch(new Request(`https://relay.test${path}`, init), on);
}

/** One end's socket. */
export class End {
  readonly #socket: WebSocket;
  readonly #got: Got[] = [];
  #waiting: (() => void) | null = null;

  constructor(socket: WebSocket) {
    this.#socket = socket;
    socket.binaryType = "arraybuffer";
    socket.addEventListener("message", ({ data }) => {
      this.#take(typeof data === "string" ? data : new Uint8Array(data as ArrayBuffer));
    });
    socket.addEventListener("close", ({ code, reason }) => this.#take({ code, word: reason }));
    // It never answers a close, and may still send after one, as a bad end would.
    socket.accept({ allowHalfOpen: true });
  }

  #take(got: Got): void {
    this.#got.push(got);
    this.#waiting?.();
  }

  send(what: string | Uint8Array): void {
    this.#socket.send(what);
  }

  leave(): void {
    this.#socket.close(1000);
  }

  /** What it gets next, waited for. */
  async next(): Promise<Got> {
    if (this.#got.length === 0) {
      await new Promise<void>((resolve, reject) => {
        const late = setTimeout(() => reject(new Error("nothing came")), PATIENCE);
        this.#waiting = () => {
          clearTimeout(late);
          this.#waiting = null;
          resolve();
        };
      });
    }
    return this.#got.shift() as Got;
  }
}

/** A name's bytes in one case: the same each time it's named there, and another case's are others. */
async function named(scope: string, what: string, bytes: number): Promise<string> {
  return hex(await sha256(new TextEncoder().encode(`${scope}/${what}`))).slice(0, 2 * bytes);
}

/** The places, doors and connections of one test, which no other test shares. */
export class Scene {
  readonly #name: string;
  readonly #on: Env;
  readonly #address: string;
  readonly #ends = new Map<string, End>();
  #unheardOf = 4_000_000_000;

  constructor(name: string, address: string, on: Env = settings()) {
    this.#name = name;
    this.#address = address;
    this.#on = on;
  }

  key(place = "home"): Promise<string> {
    return named(this.#name, `place ${place}`, 32);
  }

  door(door: string): Promise<string> {
    return named(this.#name, `door ${door}`, 16);
  }

  /** `text` with its {names} filled in. */
  async filled(text: string): Promise<string> {
    let out = "";
    let from = 0;
    for (const found of text.matchAll(/\{(pass|key|id|door|space|wide)(?::(\w+))?\}/g)) {
      const [all, kind, name = ""] = found;
      out += text.slice(from, found.index);
      if (kind === "pass") out += PASS;
      else if (kind === "key") out += await this.key(name);
      else if (kind === "id") out += await placeId(await this.key(name));
      else if (kind === "door") out += await this.door(name);
      else out += (kind === "space" ? " " : "é").repeat(Number(name));
      from = found.index + all.length;
    }
    return out + text.slice(from);
  }

  async ask(path: string, method: string, upgrade: boolean, headers: Record<string, string>): Promise<Response> {
    const filled: Record<string, string> = { "CF-Connecting-IP": this.#address };
    if (upgrade) filled.Upgrade = "websocket";
    for (const [name, value] of Object.entries(headers)) filled[name] = await this.filled(value);
    return ask(path, { method, headers: filled }, this.#on);
  }

  async connect(name: string, path: string, headers: Record<string, string>): Promise<End> {
    const { status, webSocket } = await this.ask(path, "GET", true, headers);
    expect(status, `${name} connects`).toBe(101);
    const end = new End(webSocket as WebSocket);
    this.#ends.set(name, end);
    return end;
  }

  mac(name = "mac", place = "home"): Promise<End> {
    return this.connect(name, "/v1/mac", {
      Authorization: "Bearer {pass}",
      "Forge-Place-Key": `{key:${place}}`,
    });
  }

  phone(name: string, door: string, place = "home"): Promise<End> {
    return this.connect(name, "/v1/phone", { "Forge-Place": `{id:${place}}`, "Forge-Door": `{door:${door}}` });
  }

  end(name: string): End {
    const end = this.#ends.get(name);
    if (!end) throw new Error(`no end is called ${name}`);
    return end;
  }

  /** See `settle` in cases.json. */
  async settle(name = "mac"): Promise<void> {
    this.#unheardOf += 1;
    this.end(name).send(frame(this.#unheardOf, new Uint8Array()));
    const got = await this.end(name).next();
    expect(JSON.parse(got as string)).toEqual({ t: "closed", ch: this.#unheardOf });
  }
}

/** `piece` on channel `ch`, as a Mac sends it. */
export function frame(ch: number, piece: Uint8Array): Uint8Array {
  const whole = new Uint8Array(4 + piece.length);
  new DataView(whole.buffer).setUint32(0, ch);
  whole.set(piece, 4);
  return whole;
}

export { cases };

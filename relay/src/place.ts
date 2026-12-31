// One Mac's place (docs/spec-relay.md §3.2 to §3.5): its socket, its phones' sockets, and the bytes
// between them. It stores nothing. What must outlive hibernation is in the sockets' attachments;
// the counts are in memory, since a flood keeps the object awake.

import { DurableObject } from "cloudflare:workers";
import type { Env } from "./index.ts";
import { type Why, close } from "./refusals.ts";
import {
  CHANNEL,
  CONTROLS_A_MINUTE,
  PIECE,
  PIECES_A_MINUTE,
  type ToMac,
  channelOf,
  fromMac,
  withChannel,
} from "./wire.ts";

// The attachments. Code after this must read what this code left (§3.10): that's what `v` is for.
type Mac = { v: 1; side: "mac"; doors: string[] | null; next: number };
type Phone = { v: 1; side: "phone"; door: string; ch: number };

const MINUTE = 60_000;
/** How many channels it never gave out a place remembers having called closed. */
const MOST_TOLD = 1_000;

export class Place extends DurableObject<Env> {
  /** Messages since `since`, by whose they are. */
  readonly #counts = new Map<string, { since: number; n: number }>();
  /** Channels never given out that the Mac used all the same, and was told are closed. */
  readonly #told = new Set<number>();

  override async fetch(request: Request): Promise<Response> {
    const { 0: theirs, 1: ours } = new WebSocketPair();
    if (new URL(request.url).pathname === "/mac") {
      this.#macCame(ours);
    } else {
      this.#phoneCame(ours, request.headers.get("Forge-Door") ?? "");
    }
    return new Response(null, { status: 101, webSocket: theirs });
  }

  override async webSocketMessage(socket: WebSocket, message: string | ArrayBuffer): Promise<void> {
    const end = attached(socket);
    // Let go already: what it still sends is nobody's.
    if (!end) return;
    try {
      if (end.side === "phone") this.#phoneSent(socket, end, message);
      else if (typeof message === "string") this.#macSaid(socket, end, message);
      else this.#macSent(socket, end, message);
    } catch {
      this.#failed(socket, end);
    }
  }

  override async webSocketClose(socket: WebSocket): Promise<void> {
    this.#left(socket);
  }

  override async webSocketError(socket: WebSocket): Promise<void> {
    this.#left(socket);
  }

  #macCame(socket: WebSocket): void {
    const old = this.#mac();
    if (old) this.#endMac(old.socket, "replaced", "again");
    this.ctx.acceptWebSocket(socket, ["mac"]);
    attach(socket, { v: 1, side: "mac", doors: null, next: 1 });
  }

  #phoneCame(socket: WebSocket, door: string): void {
    const mac = this.#mac();
    if (!mac?.end.doors?.includes(door)) {
      this.ctx.acceptWebSocket(socket);
      letGo(socket, mac?.end.doors ? "door" : "no_mac");
      return;
    }
    for (const old of this.#phones()) {
      if (old.end.door === door) this.#endPhone(old.socket, old.end, "replaced");
    }
    const ch = mac.end.next;
    attach(mac.socket, { ...mac.end, next: ch + 1 });
    this.ctx.acceptWebSocket(socket, [`ch:${ch}`]);
    attach(socket, { v: 1, side: "phone", door, ch });
    // It may have to close this one, and how many phones come isn't up to the Mac.
    this.#count("mac").n -= 1;
    this.#tell({ t: "open", ch, door });
  }

  #phoneSent(socket: WebSocket, phone: Phone, piece: string | ArrayBuffer): void {
    if (typeof piece === "string") return this.#endPhone(socket, phone, "bad_frame");
    if (piece.byteLength > PIECE) return this.#endPhone(socket, phone, "too_large");
    if (this.#tooMany(`from ${phone.ch}`, PIECES_A_MINUTE)) return this.#endPhone(socket, phone, "too_many");
    const mac = this.#mac();
    if (mac) send(mac.socket, withChannel(phone.ch, piece));
  }

  #macSent(socket: WebSocket, mac: Mac, frame: ArrayBuffer): void {
    if (frame.byteLength > CHANNEL + PIECE) return this.#endMac(socket, "too_large", "no_mac");
    const to = channelOf(frame);
    if (!to) return this.#endMac(socket, "bad_frame", "no_mac");
    const phone = this.#phone(to.ch);
    if (!phone) return this.#noChannel(mac, to.ch);
    if (this.#tooMany(`to ${to.ch}`, PIECES_A_MINUTE)) return this.#endPhone(phone.socket, phone.end, "too_many");
    send(phone.socket, to.piece);
  }

  #macSaid(socket: WebSocket, mac: Mac, text: string): void {
    if (this.#tooMany("mac", CONTROLS_A_MINUTE)) return this.#endMac(socket, "too_many", "no_mac");
    const said = fromMac(text);
    if (!said) return this.#endMac(socket, "bad_frame", "no_mac");
    if (said.t === "close") {
      const phone = this.#phone(said.ch);
      if (phone) this.#endPhone(phone.socket, phone.end, "closed");
      return;
    }
    attach(socket, { ...mac, doors: said.doors });
    for (const phone of this.#phones()) {
      if (!said.doors.includes(phone.end.door)) this.#endPhone(phone.socket, phone.end, "door");
    }
  }

  /** The Mac sent bytes to a channel that isn't there: they're dropped, and it's told once. */
  #noChannel(mac: Mac, ch: number): void {
    // One that was given out: it was told when the channel ended.
    const given = ch > 0 && ch < mac.next;
    if (given || this.#told.has(ch)) return;
    if (this.#told.size >= MOST_TOLD) this.#told.clear();
    this.#told.add(ch);
    this.#tell({ t: "closed", ch });
  }

  /** An end closed its socket or lost it. */
  #left(socket: WebSocket): void {
    const end = attached(socket);
    // Let go already, and the other end was told then.
    if (end) this.#end(socket, end, "closed");
  }

  /** The place failed on what an end sent. */
  #failed(socket: WebSocket, end: Mac | Phone): void {
    try {
      this.#end(socket, end, "relay");
    } catch {
      // It fails on telling the other end too. This one is closed: that comes first.
    }
  }

  #end(socket: WebSocket, end: Mac | Phone, why: Why): void {
    if (end.side === "phone") this.#endPhone(socket, end, why);
    else this.#endMac(socket, why, "no_mac");
  }

  #endPhone(socket: WebSocket, phone: Phone, why: Why): void {
    letGo(socket, why);
    this.#counts.delete(`from ${phone.ch}`);
    this.#counts.delete(`to ${phone.ch}`);
    this.#tell({ t: "closed", ch: phone.ch });
  }

  /** End the Mac's connection, and its phones': the TLS they had was with it. */
  #endMac(socket: WebSocket, why: Why, phones: Why): void {
    letGo(socket, why);
    for (const phone of this.#phones()) letGo(phone.socket, phones);
    this.#counts.clear();
    this.#told.clear();
  }

  #tell(what: ToMac): void {
    const mac = this.#mac();
    if (mac) send(mac.socket, JSON.stringify(what));
  }

  /** Count one more message for `whose`: whether that's more than `most` in this minute. */
  #tooMany(whose: string, most: number): boolean {
    const count = this.#count(whose);
    count.n += 1;
    return count.n > most;
  }

  /** The count for `whose` in this minute. */
  #count(whose: string): { since: number; n: number } {
    const now = Date.now();
    let count = this.#counts.get(whose);
    if (!count || now - count.since >= MINUTE) {
      count = { since: now, n: 0 };
      this.#counts.set(whose, count);
    }
    return count;
  }

  #mac(): { socket: WebSocket; end: Mac } | null {
    for (const socket of this.ctx.getWebSockets("mac")) {
      const end = attached(socket);
      if (end?.side === "mac") return { socket, end };
    }
    return null;
  }

  #phone(ch: number): { socket: WebSocket; end: Phone } | null {
    return phonesOf(this.ctx.getWebSockets(`ch:${ch}`))[0] ?? null;
  }

  #phones(): { socket: WebSocket; end: Phone }[] {
    return phonesOf(this.ctx.getWebSockets());
  }
}

function phonesOf(sockets: WebSocket[]): { socket: WebSocket; end: Phone }[] {
  return sockets.flatMap((socket) => {
    const end = attached(socket);
    return end?.side === "phone" ? [{ socket, end }] : [];
  });
}

/** Whose socket this is, or null once it was let go. */
function attached(socket: WebSocket): Mac | Phone | null {
  const end = socket.deserializeAttachment() as Mac | Phone | null;
  return end?.v === 1 ? end : null;
}

function attach(socket: WebSocket, end: Mac | Phone): void {
  socket.serializeAttachment(end);
}

/**
 * Close a socket and forget whose it was. A closing socket is still listed, and may still send,
 * until its end answers: without its attachment it's neither a Mac nor a phone, also after a
 * hibernation.
 */
function letGo(socket: WebSocket, why: Why): void {
  socket.serializeAttachment(null);
  close(socket, why);
}

function send(socket: WebSocket, what: string | Uint8Array): void {
  try {
    socket.send(what);
  } catch {
    // Its end just went: `webSocketClose` comes next, and tells the other one.
  }
}

// The wire (docs/spec-relay.md §3.2, §3.3, §3.5): its numbers, its control messages, the
// channel on a frame and the id of a place. Nothing here knows a socket.
//
// crates/forge-testkit/src/relay/wire.rs holds the same, and test/cases.json keeps them the same.

/** Bytes of the TLS stream in one binary message. */
export const PIECE = 65_536;
/** Bytes of the channel in front of a piece on the Mac's socket. */
export const CHANNEL = 4;
/** Bytes of a control message. */
export const CONTROL = 4_096;
/** Doors open at a place: 8 phones and a pairing. */
export const DOORS = 9;
/** Binary messages on one channel in a minute, each way. */
export const PIECES_A_MINUTE = 12_000;
/** Control messages from a Mac in a minute, besides one for each channel it was told of. */
export const CONTROLS_A_MINUTE = 600;

/** Bytes of a pass and of a place key. */
export const SECRET = 32;
/** Bytes of a place's id and of a door. */
export const ID = 16;

/** What a Mac says. */
export type FromMac = { t: "doors"; doors: string[] } | { t: "close"; ch: number };
/** What the relay says to a Mac. */
export type ToMac = { t: "open"; ch: number; door: string } | { t: "closed"; ch: number };

/** Whether `text` is `bytes` bytes as lowercase hex, and nothing else. */
export function isHex(text: unknown, bytes: number): text is string {
  return typeof text === "string" && text.length === bytes * 2 && /^[0-9a-f]+$/.test(text);
}

export function hex(bytes: Uint8Array): string {
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

export async function sha256(bytes: Uint8Array<ArrayBuffer>): Promise<Uint8Array> {
  return new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
}

/** The hash `PASSES` holds for a pass: SHA-256 of its 64 characters. */
export async function passHash(pass: string): Promise<string> {
  return hex(await sha256(new TextEncoder().encode(pass)));
}

/** The id of the place that `key`, 32 bytes as hex, opens. */
export async function placeId(key: string): Promise<string> {
  const name = new TextEncoder().encode("forge-relay place v1\0");
  const bytes = Array.from({ length: SECRET }, (_, i) => Number.parseInt(key.slice(2 * i, 2 * i + 2), 16));
  return hex((await sha256(new Uint8Array([...name, ...bytes]))).slice(0, ID));
}

/** What a Mac's text says, or null if it's no control message. */
export function fromMac(text: string): FromMac | null {
  if (new TextEncoder().encode(text).length > CONTROL) return null;
  let said: unknown;
  try {
    said = JSON.parse(text);
  } catch {
    return null;
  }
  if (typeof said !== "object" || said === null) return null;
  const { t, doors, ch } = said as Record<string, unknown>;
  if (t === "doors" && Array.isArray(doors) && doors.length <= DOORS && doors.every((d) => isHex(d, ID))) {
    return { t, doors };
  }
  if (t === "close" && Number.isInteger(ch) && (ch as number) >= 0 && (ch as number) <= 0xffff_ffff) {
    return { t, ch: ch as number };
  }
  return null;
}

/** `piece` with its channel in front, as the Mac gets it. */
export function withChannel(ch: number, piece: ArrayBuffer): Uint8Array {
  const frame = new Uint8Array(CHANNEL + piece.byteLength);
  new DataView(frame.buffer).setUint32(0, ch);
  frame.set(new Uint8Array(piece), CHANNEL);
  return frame;
}

/** The channel and the piece of a Mac's frame, or null if it's too short to name one. */
export function channelOf(frame: ArrayBuffer): { ch: number; piece: Uint8Array } | null {
  if (frame.byteLength < CHANNEL) return null;
  return { ch: new DataView(frame).getUint32(0), piece: new Uint8Array(frame, CHANNEL) };
}

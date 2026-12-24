// Every answer when something's wrong (docs/spec-relay.md §3.6). Each is a number and one fixed
// word: none ever holds anything the relay was sent.

const BEFORE_THE_UPGRADE = {
  bad_request: 400,
  pass: 401,
  not_found: 404,
  upgrade: 426,
  slow_down: 429,
  relay: 500,
} as const;

const AFTER_IT = {
  /** The relay's own failure. */
  relay: 1011,
  bad_frame: 4400,
  door: 4403,
  no_mac: 4404,
  closed: 4408,
  replaced: 4409,
  again: 4410,
  too_large: 4413,
  too_many: 4429,
} as const;

/** Why a socket is closed. */
export type Why = keyof typeof AFTER_IT;

/** Refuse a request before its upgrade. */
export function refuse(word: keyof typeof BEFORE_THE_UPGRADE): Response {
  return Response.json({ error: word }, { status: BEFORE_THE_UPGRADE[word] });
}

/** Close a socket, and say why. */
export function close(socket: WebSocket, why: Why): void {
  try {
    socket.close(AFTER_IT[why], why);
  } catch {
    // It's gone already, which is what was wanted.
  }
}

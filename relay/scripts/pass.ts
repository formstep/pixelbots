// `pnpm run pass`: a new relay pass and its hash (docs/spec-relay.md §3.8). It writes neither down.

import { SECRET, hex, passHash } from "../src/wire.ts";

const pass = hex(crypto.getRandomValues(new Uint8Array(SECRET)));
console.log(`pass, for the Mac's owner:           ${pass}`);
console.log(`its SHA-256, for the relay's PASSES: ${await passHash(pass)}`);

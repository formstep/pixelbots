// The Worker (docs/spec-relay.md §3.3, §3.8): which route, the limit for each address, the headers
// and the pass. It hands a connection to its place, which it tells the side and the door and
// nothing else: the pass and the place key end here.

import type { Place } from "./place.ts";
import { refuse } from "./refusals.ts";
import { ID, SECRET, isHex, passHash, placeId } from "./wire.ts";

export { Place } from "./place.ts";

export interface Env {
  PLACE: DurableObjectNamespace<Place>;
  /** `workerd` may have none (§3.13): then nothing counts requests. */
  EACH_ADDRESS?: RateLimit;
  /** Where places are made; empty for nowhere in particular. */
  JURISDICTION?: string;
  /** The SHA-256 of each pass, with commas between. Without it no Mac gets in. */
  PASSES?: string;
}

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    try {
      return await answer(request, env);
    } catch {
      return refuse("relay");
    }
  },
};

async function answer(request: Request, env: Env): Promise<Response> {
  const { pathname } = new URL(request.url);
  if (pathname === "/v1/health") return Response.json({ relay: 1 });
  if (pathname !== "/v1/mac" && pathname !== "/v1/phone") return refuse("not_found");
  if (request.method !== "GET" || request.headers.get("Upgrade")?.toLowerCase() !== "websocket") {
    return refuse("upgrade");
  }
  // Before the pass is looked at, so guessing one is slowed too.
  const address = request.headers.get("CF-Connecting-IP") ?? "";
  if (env.EACH_ADDRESS && !(await env.EACH_ADDRESS.limit({ key: address })).success) {
    return refuse("slow_down");
  }
  return pathname === "/v1/mac" ? mac(request.headers, env) : phone(request.headers, env);
}

async function mac(headers: Headers, env: Env): Promise<Response> {
  if (!(await isPass(headers.get("Authorization"), env.PASSES))) return refuse("pass");
  const key = headers.get("Forge-Place-Key");
  if (!isHex(key, SECRET)) return refuse("bad_request");
  return connect(env, await placeId(key), "mac", {});
}

async function phone(headers: Headers, env: Env): Promise<Response> {
  const place = headers.get("Forge-Place");
  const door = headers.get("Forge-Door");
  if (!isHex(place, ID) || !isHex(door, ID)) return refuse("bad_request");
  return connect(env, place, "phone", { "Forge-Door": door });
}

async function isPass(authorization: string | null, passes: string | undefined): Promise<boolean> {
  const pass = authorization?.startsWith("Bearer ") ? authorization.slice("Bearer ".length) : null;
  if (!isHex(pass, SECRET)) return false;
  const known = (passes ?? "").split(",").map((hash) => hash.trim());
  return known.includes(await passHash(pass));
}

function connect(env: Env, place: string, side: "mac" | "phone", headers: Record<string, string>): Promise<Response> {
  const places = env.JURISDICTION
    ? env.PLACE.jurisdiction(env.JURISDICTION as DurableObjectJurisdiction)
    : env.PLACE;
  return places
    .get(places.idFromName(place))
    .fetch(`https://place/${side}`, { headers: { ...headers, Upgrade: "websocket" } });
}

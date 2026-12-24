// What the relay's files may not say (docs/spec-relay.md §3.7): `pnpm run check` runs this.

import { expect, test } from "vitest";
import packageJson from "../package.json";
import wranglerJsonc from "../wrangler.jsonc?raw";

const sources = import.meta.glob("../src/**", { query: "?raw", import: "default", eager: true }) as Record<
  string,
  string
>;

test("no file in src/ has a word for a log or for storage", () => {
  expect(Object.keys(sources)).toContain("../src/place.ts");
  for (const [file, source] of Object.entries(sources)) {
    expect(source, file).not.toMatch(/\bconsole\b/);
    expect(source, file).not.toMatch(/\bstorage\b/);
  }
});

test("wrangler.jsonc turns off every log and the preview addresses", () => {
  // A comment would have to be taken out first: the file has none.
  const config = JSON.parse(wranglerJsonc);
  expect(config.observability).toEqual({
    enabled: false,
    logs: { enabled: false, invocation_logs: false },
    traces: { enabled: false },
  });
  expect(config.logpush).toBe(false);
  expect(config.preview_urls).toBe(false);
  expect(config.send_metrics).toBe(false);
  // Others that would get what the Worker writes, or a second set of all these.
  for (const other of ["tail_consumers", "streaming_tail_consumers", "analytics_engine_datasets", "env"]) {
    expect(config, other).not.toHaveProperty(other);
  }
});

test("the relay needs no package when it runs", () => {
  expect(packageJson).not.toHaveProperty("dependencies");
  for (const source of Object.values(sources)) {
    const from = [...source.matchAll(/ from "([^"]+)"/g)].map(([, name = ""]) => name);
    expect(from.filter((name) => !name.startsWith("./") && name !== "cloudflare:workers")).toEqual([]);
  }
});

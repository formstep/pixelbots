import { cloudflareTest } from "@cloudflare/vitest-plugin";
import { defineConfig } from "vitest/config";
import { passHash } from "./src/wire.ts";
import { PASS } from "./test/pass.ts";

export default defineConfig(async () => ({
  // A test waits for each message by itself, and not for long (`End.next`). This only ends one that
  // hangs on something else.
  test: { testTimeout: 300_000 },
  plugins: [
    cloudflareTest({
      wrangler: { configPath: "./wrangler.jsonc" },
      miniflare: {
        // No request to Cloudflare for a real one.
        cf: false,
        bindings: {
          // Only Cloudflare has jurisdictions.
          JURISDICTION: "",
          // Another Mac's first, as an operator may paste them.
          PASSES: `${await passHash("0".repeat(64))}, ${await passHash(PASS)}\n`,
        },
      },
    }),
  ],
}));

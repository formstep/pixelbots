import { cloudflareTest } from "@cloudflare/vitest-pool-workers";
import { defineConfig } from "vitest/config";
import { passHash } from "./src/wire.ts";
import { PASS } from "./test/pass.ts";

export default defineConfig(async () => ({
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

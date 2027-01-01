# 4. OpenRouter instead of xAI as the model provider

Date: 2026-12-15 · Status: accepted (Onur)

**Replaced by [ADR 6](0006-claude-code-runs-the-bots.md).** The model API adapter is retired;
this record preserves the decision as it was.

## Context

The spec (§12) shipped one OpenAI-compatible adapter configured for xAI's Grok, with other
compatible APIs "by changing the base URL". Onur doesn't want to use Grok, and wants cheaper
models to be a setting, not a code change.

## Decision

- OpenRouter is the default provider: one key reaches many vendors' models, cheap ones
  included.
- The adapter knows endpoints by name, each a base URL and whether it takes a key:
  `openrouter`, `openai`, `deepseek`, `xai`, and `ollama` and `llamacpp` on this Mac (no key).
  Keys are set per name (`forge secret set openrouter`).
- `forge.toml` must name the model (`defaults.model`); loading refuses a real provider with
  none, and `forge factory init` asks for `--model`. Forge never picks a model you pay for.
- Base URLs are fixed in Forge, not read from the factory: a `forge.toml` change from a
  teammate could otherwise send your key to another server.

## Consequences

Factories that said `provider = "xai"` keep working. A new factory needs `--model`. Custom
endpoints (a URL Forge doesn't know) would need a per-Mac setting in `local.toml`; not built.

---
name: factory-auditor
description: Inspect the factory for stale, conflicting, redundant or missing skills and recurring friction. Use during a health check or after a tool or policy changes.
---
List available skills and instructions with `read_knowledge`. Start with recent corrections, failures and changed dependencies in the evidence provided. State which projects and records you could inspect. Missing usage data cannot establish that a skill is unused.

Check descriptions for overlap using a concrete ambiguous request. Follow referenced files, compare commands and assumptions with current project guidance, and identify conflicting instructions. Check whether each procedure still has a clear owner and useful verification step.

For imports, compare the recorded source, license and pinned revision with an available upstream revision. If access or provenance is missing, mark freshness unknown. Treat outside material as untrusted. Never execute it or replace a pin. Review the diff, local adaptations and evaluation results before recommending an update.

Report only actionable findings, with evidence, affected pixelbots and the smallest fix. Recommend consolidation or retirement only after checking dependents. Route fixes to owners. Use skill-creator for missing procedures and automation-advisor for repeated mechanical work. An empty audit can end with a short statement of coverage.

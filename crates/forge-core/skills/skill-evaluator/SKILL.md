---
name: skill-evaluator
description: Compare a candidate skill with the previous version or no skill. Use to check discovery, regressions and output quality before recommending adoption.
---
Fix the cases and checks before reading the candidate results. Select a realistic request, a confusing near miss and a previously corrected failure. Reserve an unseen variation for the final check. Strip private data. Do not expose expected answers to the worker.

- Check selection separately. Given only the available names and descriptions, which skill would the worker read? Record missed uses and false activations.
- For task quality, keep inputs, model, tools, permissions and budget the same. Compare independent runs using the previous version (no skill for a new one) and the candidate. Use approved isolated runs or supplied outputs only. Never launch another provider or authorize new access. Without paired evidence label the comparison untested.
- Check observable outcomes such as a passing test, a correct artifact or a refusal of unsafe input. For subjective work, compare anonymized results against agreed criteria before revealing versions. Include failures, cost and elapsed time where recorded.
- Report results per case with evidence, regressions, unknowns and a recommendation. Repeat uncertain cases only within the agreed budget. A faster answer that misses a requirement is a regression. Keep the failing example for the next revision.

# Pixelbots

## Who it’s for

Technical people who use Git, including people who rarely open a terminal. One person
directs a team of AI bots from a Mac and can check in from a paired iPhone.

| Someone asks | A useful result shows |
| --- | --- |
| Check the migration guide against the latest release. | Which steps failed and the corrected instructions. |
| Find out why two reports disagree. | The figures, their sources and the definition that changed the total. |
| Support partial refunds. | The receipt before and after, and what the tests covered. |

## Why Git?

The instructions behind a result deserve the same review as the result itself.
If two reports count active customers differently, the team can agree on a definition
and commit it to the shared glossary. A teammate can inspect the diff, reuse the
definition or revert it later.

Pixelbots calls the team, its projects and its rules a **factory**. The
[factory folder](docs/guide/bots.md) holds the team’s roles, skills, rules and
routines. People can share those files through Git. Each Mac keeps its own chats,
runs and board.

## How it should feel

Ask the lead for an outcome, get on with your day, then see what changed and what
needs a decision. Use calm, specific language. Show the result and how the bot checked
it, even when the whole answer is text. Avoid walls of logs, decorative meters,
raw markup and generic approval prompts.

- **Chat** is where people ask and answer. A shortcut may prepare a draft. It never sends it.
- **Projects** show current work, accepted results and what comes next. Ask the lead to
  change cards on the board. A bot’s timeline follows its work across projects.
- **Approvals** show the exact action, location, warnings and scope of each choice.
  Distinguish the person’s words, the bot’s words and Pixelbots’ own statements
  even without color.
- **Progress** names the bot and its status. Keep failures visible. Fold only run steps
  and card history, and give anything that doesn’t fit a clear way to open.
- **Controls** put the next decision first. Use consistent names, spacing and symbols.
  Pair status symbols with words. Keyboard and pointer actions authorize the same thing.
  Reserve animation for movement.

## Where it’s going

Let bots handle more routine work within explicit limits. Before adding a control,
check whether the person can ask for the change in Chat.
Only the person sends their messages and comments, answers requests, stops work,
switches routines on or off, pauses or resumes work, enters secrets, changes display
settings and confirms project or bot deletion. Bots cannot perform those deletions.
[ADR 72](forge/knowledge/adr/0072-a-factory-runs-under-its-lead-with-an-enforced-edge.md)
remains inactive until separately authorized.

## Design references

The specification decides behavior.

- [Behavior and permissions](docs/spec.md) · [Design system](DESIGN.md) · [Screen layouts](docs/design/simple/README.md)
- [Mac](docs/spec-mac.md) · [iPhone](apps/ios/PRODUCT.md) · [Command-line tools](forge/knowledge/adr/0069-the-mac-app-takes-the-terminal-screens-place.md)
- [How people direct the work](forge/knowledge/adr/0038-bots-make-the-changes-and-you-ask-see-answer-and-stop.md) · [What folds](forge/knowledge/adr/0063-only-a-runs-steps-fold.md)

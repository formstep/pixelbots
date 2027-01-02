# Pixelbots

<!-- impeccable:product-schema 1 -->

## Platform

adaptive

## Product Purpose

One person directs a team of pixelbots from a Mac and checks in from a paired iPhone.
They ask for an outcome in Chat, review the result and decide when a bot needs permission.

## Users

Pixelbots serves technical people who use Git, including those who rarely open a terminal.
They need to see what changed and how the bot checked it.

| Someone asks | A useful result shows |
| --- | --- |
| Check the migration guide against the latest release. | Which steps failed and the corrected instructions. |
| Find out why two reports disagree. | The figures, their sources and the definition that changed the total. |
| Support partial refunds. | The receipt before and after, and what the tests covered. |

## Positioning

A factory keeps its team’s roles, skills, rules and routines in files that people can
review and share through Git. Each Mac keeps its own chats, runs and board.

### Why Git?

The instructions behind a result deserve the same review as the result itself.
If two reports count active customers differently, the team can agree on a definition
and commit it to the shared glossary. A teammate can inspect the diff, reuse the
definition or revert it later.

## Operating Context

Pixelbots calls the team, its projects and its rules a **factory**. The Mac runs the
factory and holds its [factory folder](docs/guide/bots.md). The iPhone lets its owner
read updates, answer questions and direct the work while away from the Mac.

## Product Principles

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

## Capabilities and Constraints

Let bots handle more routine work within explicit limits. Before adding a control,
check whether the person can ask for the change in Chat.
Only the person sends their messages and comments, answers requests, stops work,
switches routines on or off, pauses or resumes work, enters secrets, changes display
settings and confirms project or bot deletion. Bots cannot perform those deletions.
[ADR 72](forge/knowledge/adr/0072-a-factory-runs-under-its-lead-with-an-enforced-edge.md)
remains inactive until separately authorized.

## Evidence on Hand

The [demo factory screen list](apps/ios/DESIGN.md#the-places) names the screens
that can be opened with sample data. Use those screens and the
[app tests](apps/ios/Packages/ForgeKit/Tests/ForgeUITests) to check layout and behavior.
The examples above describe tasks and expected evidence.

### Design references

The specification decides behavior.

- [Behavior and permissions](docs/spec.md) · [Design system](DESIGN.md) · [Screen layouts](docs/design/simple/README.md)
- [Mac](docs/spec-mac.md) · [iPhone](apps/ios/PRODUCT.md) · [Command-line tools](forge/knowledge/adr/0069-the-mac-app-takes-the-terminal-screens-place.md)
- [How people direct the work](forge/knowledge/adr/0038-bots-make-the-changes-and-you-ask-see-answer-and-stop.md) · [What folds](forge/knowledge/adr/0063-only-a-runs-steps-fold.md)

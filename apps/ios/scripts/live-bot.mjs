// What the bots of live.mjs's made-up Mac say: the model behind the fake `claude`, over the socket
// that FORGE_FAKE_MODEL names (crates/forge-llm/src/remote.rs has the lines). No model is called.
//
// By the last line a bot was written to:
//   run `touch x`    it asks to run that command
//   ask me           it asks you to pick one of two
//   anything else    it says it back
// Then it says what it was told of the command, or that you answered.

import { createServer } from "node:net";
import { createInterface } from "node:readline";

const QUESTION = {
  about: "the button on the cart page",
  question: "Which button goes on the cart page?",
  choices: ["black", "white with an outline"],
};

let calls = 0;
function calling(name, words) {
  calls += 1;
  return [{ id: `live-${calls}`, name, arguments: JSON.stringify(words) }];
}

function turn(messages) {
  const last = messages.at(-1);
  if (last?.role === "tool") return { text: `I was told: ${last.content}`, tool_calls: [] };
  const words = messages.findLast((message) => message.role === "user")?.content ?? "";
  const line = words.split("\n").at(-1);
  const command = line.match(/run `([^`]+)`/)?.[1];
  if (command !== undefined) {
    const reason = "You asked for it.";
    return { text: "I need your yes.", tool_calls: calling("run_command", { command, reason }) };
  }
  if (line.includes("ask me")) {
    return { text: "I need you to pick one.", tool_calls: calling("ask_you", QUESTION) };
  }
  return { text: `You said: "${line}".`, tool_calls: [] };
}

/** Answers on `socket` until the program ends. */
export function serveBots(socket) {
  const server = createServer((connection) => {
    connection.on("error", () => {});
    createInterface({ input: connection }).once("line", (asked) => {
      const its = turn(JSON.parse(asked).messages);
      const usage = { input_tokens: 1000, cached_tokens: 0, output_tokens: 40 };
      connection.write(`${JSON.stringify({ type: "delta", text: its.text })}\n`);
      connection.end(`${JSON.stringify({ type: "done", ...its, usage })}\n`);
    });
  });
  return new Promise((resolve, reject) => {
    server.on("error", reject).listen(socket, () => {
      server.unref();
      resolve();
    });
  });
}

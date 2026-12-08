# Proposal: local answers from memory (not built)

Status: proposal, 2026-12-08. Nothing here is implemented. It builds on the optional Ollama
semantic ranking (`plutos memory embed`, `lib/memory-embed.mjs`).

## Goal

Let an owner who runs a local model ask a question and get a short answer written from the
project's own memory records, with every sentence tied to a record id, without any text leaving
the machine. Retrieval is already hybrid (keywords plus meaning); this adds only the answer step.

## What the local LLM would do

- One verb: `plutos memory ask "<question>"`, and later one optional MCP tool. Nothing else calls it.
- Input: the question and the top cards from the hybrid find (at most 3 to 5, each clipped to 500
  characters). Never the whole memory, never code files.
- Output: two to four sentences, each ending with the record id it rests on, then the cards
  themselves. An answer sentence without an id is dropped before it is shown.
- When find returns no card above the floor, there is no model call: the answer is "no record".
- The model is an Ollama chat model named the same way as the embedding model, per machine.

## What stays optional

- Off unless a chat model is named. No model, no Ollama: the verb says so and shows the cards.
- The brief, the hooks, `session_start` and `plutos_context_for_task` never call the chat model:
  those paths must stay fast and deterministic.
- The answer is never written into CONTEXT.json, CONTINUITY.md or the board. The files stay the
  truth; an answer is a reading aid, not a record.

## Privacy boundary

- Only a local endpoint is allowed: the URL must resolve to localhost or a private address, or the
  owner sets an explicit override. No cloud key is read or stored.
- Prompts and answers are not logged beyond the usage counter.
- A connected cloud client (OpenCode with a hosted model, any other) still receives whatever it
  asks Plutos for; the local answer step does not change that, and `plutos connect` keeps warning.

## Main risks

- **Confident wrong answers.** Small local models paraphrase loosely. Mitigation: cite-or-drop,
  the existing floor and false-premise refusal, and always showing the cards under the answer.
- **Speed.** A 4B model on CPU can take tens of seconds. Mitigation: never on a hot path; a hard
  timeout falls back to the cards.
- **Scope creep into a second assistant.** Plutos coordinates AIs; it should not become one. The
  verb answers questions about the memory only, and stays one command.
- **Measuring value.** It ships only if, on real questions from the owner's projects, owners prefer the cited
  answer over the plain cards; otherwise it stays a proposal.

## Recommendation

Use the semantic ranking first on real projects. Build `memory ask` only if reading three cards
turns out to be the slow part; it is then about one small module and one test, with the rules above.

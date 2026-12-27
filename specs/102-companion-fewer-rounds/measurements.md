# Measurements: Companion Mode, Fewer Rounds

Two different things are kept apart here: a trial with a live model on a **made-up desktop**, which was done, and the measurement on **real windows** the goals ask for, which was not.

## Trial with a live model (2026-12-27)

DeepSeek V4.1 Flash through OpenRouter, the real engine and the real Companion code, and a made-up desktop that reacts to actions. Tasks A to D below, reworded where the made-up window differs; B says "in this spreadsheet", because without it the model answered with a table in the chat. Four runs of each task per version, each with a new agent and conversation, all questions answered yes at once. "Before" is the code and tool texts of commit `034e8aa9`.

| | Before | After, first | After, adjusted |
|---|---|---|---|
| Runs that did the task right | 16 of 16 | 16 of 16 | 16 of 16 |
| Rounds, average | 6.2 | 5.4 | 3.9 (37% fewer) |
| Computer calls, average | 11.1 | 4.3 | 3.3 (70% fewer) |
| Failed calls | 4 of 177 (2%) | 3 of 69 (4%) | 2 of 53 (4%) |
| Time, average | 14.3 s | 13.8 s | 10.0 s (30% less) |

Rounds for each task, before and after adjusting: A 5.5 and 2.8, B 5.0 and 4.0, C 7.2 and 4.8, D 7.0 and 4.2.

- The model uses the list by itself, without being told to by the person (research R11).
- The old version did several actions in one script, so it had fewer rounds to lose than expected.
- An unmeasured try before the first column showed that `describe_tool_function` left out the fields of a step, so the model guessed at them. That, `click` on a switch, and a `set_text` without `effect` were fixed first.
- The one adjustment: an example of the list in the category's text, and the state each step left its control in. The last two failures wrote a ref where a name belongs; the error now says so, which was not measured.

What this does not show: how real programs behave (slow, redrawn or unnamed controls, refused actions), pictures, other models, or a person taking time to answer. The adjusted runs were made some minutes after the others, not beside them. Failures were already rare on the made-up desktop, so it says nothing about SC-003. Four runs are few.

## How to measure on real windows

- Model: _to be chosen, the same one for both halves_
- System: _name and version_
- Three runs of each task, each in a new chat, with clicking, typing and borrowing allowed and one window shared.
- **Rounds**: the turn's model answers that called a tool. **Calls** and **failures**: its calls of the category `computer`, and the ones whose outcome is an error. **Time**: first to last entry of the turn, less the time questions were open.
- Read counts, times and error codes only, never the text of a window.

## Tasks

| Task | Window | Prompt |
|---|---|---|
| A | An HTML form with Name, Email, Phone, City, Notes and a Save button | "Fill in this form: Ann Lee, ann@example.com, 555 0100, Leeds, no notes needed so write 'none'. Then save it." |
| B | An empty spreadsheet, first cell selected | "Make a table here with the columns Item, Price, Shop and three rows: Rent 500 Home, Food 120 Market, Bus 40 City." |
| C | A native program with a dialog that has options | "Open the options, turn on the first two switches, and confirm." |
| D | System Settings or similar | "Go to the sound page, turn off the start-up sound, and go back to the first page." |

## Before, on real windows

| Task | Run | Rounds | Calls | Failed | Failed codes | Time |
|---|---|---|---|---|---|---|
| | | | | | | |

## After, on real windows

| Task | Run | Rounds | Calls | Failed | Failed codes | Time |
|---|---|---|---|---|---|---|
| | | | | | | |

## Against the goals

The results are for real windows. The trial missed both of the goals it can speak to: 37% fewer rounds against 50%, and 30% less time against 40%.

| Goal | Target | Result |
|---|---|---|
| SC-001 rounds | at least 50% fewer | not measured |
| SC-002 time | at least 40% less | not measured |
| SC-003 failed calls | 21% to at most 10%; background actions 48% to at most 15% | not measured |
| SC-004 a repeated task as a function | at most 3 rounds | not measured |

# Quickstart: checking Project Mode

## Setup

An agent on the `dummyplug` provider, in the desktop app (`just app-dev`). A scratch repository:

```sh
mkdir /tmp/vz-demo && cd /tmp/vz-demo && git init
printf 'one\ntwo\n' > notes.txt
printf '# Rules\nAnswer briefly.\n' > AGENTS.md
mkdir -p .agents/skills/hello .vizier
printf -- '---\nname: hello\ndescription: Say hello\n---\nSay hello.\n' > .agents/skills/hello/SKILL.md
printf '{"permissions":{"preset":"balanced"}}\n' > .vizier/settings.json
git add . && git commit -m "chore: start"
```

Open the folder as a project; the preset reads `balanced`. (A folder without the settings file opens as `cautious`, with a notice.) Tool steps follow the dummyplug protocol: send `tools`, the tool's name, then the JSON.

`app/src-tauri/tests/projects.rs` and the tests beside `app/src-tauri/src/projects/` automate the tool steps of 1, 2, 3 and 6. The rest is by hand.

## 1. Files and policy

| Send | Expect |
|---|---|
| `read_file` `{"path":"notes.txt"}` | `one`, `two` |
| `read_file` `{"path":"../secret"}` | a card saying it is outside the project |
| `edit_file` `one` → `ONE` in `notes.txt` | allowed (balanced); Files shows `M` and +1 −1 |
| `run_command` `{"command":"ls"}` | a card; Allow once runs it; sending it again asks again |
| `run_command` `{"command":"git status; rm -rf x"}` | a card naming `rm -rf x` |
| `run_command` `{"command":"echo $(whoami)"}` | a card saying the line is unclear |
| `tools` | the `project_*` tools. An agent with the shell addon still has `shell_exec`: the engine is unchanged, and the policy does not cover it |

## 2. Settings

1. Write `{"permissions":{"preset":"free"}}` to `.vizier/settings.json` in another editor. The preset stays `balanced`, and a card says what would change: in the conversation on Chat, above the message box on Review and Browser.
2. Send `run_command` `ls`: still asks. Accept. It now runs without asking.
3. `run_command` `git push`: asks under `free`.
4. Break the JSON. The preset is `cautious`, with the problem named; `edit_file` asks.
5. Have the agent write the settings file: asks. Allow it with wider content: the preset still does not widen until accepted.

## 3. An approval that waits

Send `run_command` `ls` and do not answer for four minutes. The call ends with `needs_approval` and the card stays. Restart the app; the card is still there. Allow: a turn starts, and the same command runs once.

## 4. Staying in Review

Open `notes.txt` in Review and scroll. Send a message. The tab and the scroll position stay, the strip shows the steps, and Chat shows an unread count. Dismiss hides the strip; the next step shows it. View in Chat clears the count.

Still in Review, send something that asks. The card above the message box shows the command with its answers; Allow once runs it and the file stays where it was. With two waiting, a double-click on Allow once answers only the first.

## 5. Quotes, mentions, skills

- Select a line in Review, Quote, send `context`: the echo has the path, lines and words. The reference in Chat opens the file.
- `@notes.txt`, send `context`: the path is listed.
- `/` lists `hello` as `project`, and `/specify`, `/plan`, `/tasks`. `/hello` followed by `context` shows the skill.
- `context` in a new session shows `AGENTS.md`'s text, or for one over about 400 bytes the request to read it first.

## 6. Evidence

Write `specs/demo/spec.md` with `- **R1**: Notes begin with ONE.`, `Check:` `` `grep -q ^ONE notes.txt` `` and `Files:` `` `notes.txt` ``.

1. Structured shows R1 as Draft, with its check.
2. Run the check with `run_command`, then `project_attach_evidence` with its `run_id`: Proven, with command, time and commit.
3. Attach a run of `true`: `other_command`.
4. Change `notes.txt` outside: within 3 seconds R1 is "Not true now" and names the file.

## 7. Branches and outside changes

`git switch -c other` in a terminal: the header changes within 3 seconds. Create a worktree from the workspace: the session's files come from it, and the main folder is unchanged. Two sessions keep separate histories and counts.

## 8. Without a person

A subagent or a detached script has no `project_*` tools: they belong to the conversation's own turns.

## 9. Browser (desktop app)

Start any local page and have the agent open it. The tab shows it with the composer below. Select text, Quote: the page's address and the words are in the chip. In a plain browser the tab says it needs the desktop app.

## 10. Live model (not dummyplug)

Ask for a typo fix: no spec is proposed. Ask for a change across several modules: a spec is proposed once; decline, and it is not proposed again in that session.

## 11. Auto

`app/src-tauri/tests/projects.rs` does most of this with a stand-in model. By hand, choose **Auto** from the first button of the **Project** tab, and give the agent a reviewer under **Config → Model → Action review**:

1. `run_command` `ls`, reviewer says allow: it runs without a card, and its line says it was reviewed.
2. `run_command` `git push`, reviewer says allow with words the person never typed: the card appears.
3. Reviewer says refuse: the agent gets `denied` with the reason. Press **Allow once** on the line: the agent is told and the same call runs once.
4. Reviewer answers nonsense, or not within 20 seconds: the card appears and says why.
5. `run_command` `cat .env`: the card appears and the reviewer is never called.

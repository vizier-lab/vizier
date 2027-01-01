# Contract: UI pieces

The [mockup](../../../design/mockups/user-profile.html) decides the look. Each piece is built in `design/` with a story before `webui/` uses it.

## `design/`

| Piece | Contract |
|---|---|
| `lib/face.ts` | `defaultLook(id)`, `shuffledLook(look)`, `drawFace(look, { wide })`, part and color lists. Pure; no network |
| `Avatar` | gains `look`; `src` still wins, and the drawn face shows if the photo fails to load. Without `look` it draws as today, for unlinked senders |
| `PersonPortrait` | card of 240 by 336 as `AgentPortrait`; name in text color; row of at most 4 agents and the total, none at 0 |
| `AgentPortraits` | also takes `personFor(id)` for `data-person`; one card at a time for both kinds |
| `ShuffleFace` | large face with Shuffle, undo and Customize |
| `AvatarEditor` | `Dialog` with Drawn and Photo, `ImageCropper` for a photo; `onSave({ look, kind, photo? })` |
| `UserMessage`, `UserMenu`, `ShareList` | take the person's id and look; `UserMenu` gains "Your profile" and "Change your avatar" |

`UserMenu`'s rail face carries `data-person`, and `data-no-portrait` while its menu is open. The desktop app's accounts and problem badges stay.

## `webui/`

- `stores/people.ts`: screens ask by id; requests made together become one (up to 100); cached until `person_changed`, `resync` or a reconnect. One's own entry updates at once after saving.
- `PersonFace` and the name come from that store, never from a username.
- `LivePersonPortrait` shows the person at once and adds the agent row when it arrives, kept for a minute.
- `RequireAuth` sends a person whose `welcome` is due to `/welcome`, then back to the address they asked for. Companion windows are left alone.
- `/settings/profile?avatar` opens the editor, for the menu entry.
- Saving the avatar is separate from the form's Save bar.

## Where people are shown

Rail and phone menu, chat messages, Users, share dialog and lists, agent access, the owner on an agent's card, connect confirmation. Public share pages do not change.

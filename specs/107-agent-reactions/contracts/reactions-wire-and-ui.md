# Contract: wire and UI

## Wire

No new frame or route. The `reactions` frame (`message_uid`, full set) may now name a person's
message; history reads return its `reactions` too. Each entry:

```json
{ "user_id": "aria", "user_name": "Aria", "emoji": "👀", "kind": "agent" }
```

A socket `reaction` from a person on their own message is still ignored.

A reaction-only turn ends with the usual response, `message.content: ""`.

## design

- `UserMessage` takes `reactions?: ReactNode`, placed over the bubble's bottom-left corner
  (bottom-right when `side="left"`), with room reserved under the bubble. With no words there is no
  bubble: it sits under the attachments.
- `ReactionMark({ emoji, who })`: the not-pressable pill of the mockup (23px, emoji only), title and
  accessible name "<emoji> from <who>".

## WebUI

- A person's message (stored or read mid-turn) draws one mark per emoji from agent entries.
- `react_to_message` is no trail event, live or reloaded, and sets no live "using a tool" label.
- A turn that reacted and ended with empty text and no attachments draws no reply block (an empty
  reply with no reaction draws as it does today). Such a turn with nothing else to show
  (no trail, no message) draws no agent header either.

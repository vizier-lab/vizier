# `input` says where in the work this is (`at`) and what is about to go on (`value`). The value
# of the last line is the answer: `go_on`, `change` with a new value, or `deny` with a reason.
settings = input["settings"]
value = input["value"]
seen = str(value).lower()
answer = {"do": "go_on"}

if input["at"] == "reply":
    text = value["text"]
    for word in settings["removed"]:
        if word:
            text = text.replace(word, "[removed]")
    if text != value["text"]:
        value["text"] = text
        answer = {"do": "change", "value": value}

for word in settings["refused"]:
    if word and word.lower() in seen:
        # Never the word itself: the reason is shown and kept.
        answer = {"do": "deny", "reason": "it has something in it that must not pass"}

answer

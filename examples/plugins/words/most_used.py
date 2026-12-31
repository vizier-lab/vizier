# `input` holds what the agent gave and, under `settings`, what is set for that agent.
# The value of the last line is the answer.
left_out = [word.lower() for word in input["settings"]["left_out"]]
counts = {}
for word in input["text"].lower().split():
    word = word.strip(".,;:!?\"'()")
    if word and word not in left_out:
        counts[word] = counts.get(word, 0) + 1
most_first = sorted(counts, key=lambda word: (-counts[word], word))
[{"word": word, "times": counts[word]} for word in most_first[: input["most"]]]

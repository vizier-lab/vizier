// Notes one conversation adds to what this client says of itself: an app's state, while the app
// is open beside it. Keyed by `topicKey`.

const notes = new Map<string, string[]>()

export function setTopicNotes(topic: string, lines: string[]): () => void {
    notes.set(topic, lines)
    return () => {
        if (notes.get(topic) === lines) notes.delete(topic)
    }
}

export const topicNotes = (topic: string): string[] => notes.get(topic) ?? []

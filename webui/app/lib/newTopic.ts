import { nanoid } from 'nanoid'

// Conversations this window made up: there is no history to wait for.
const fresh = new Set<string>()

export function newTopicId(): string {
    const id = nanoid(10)
    fresh.add(id)
    return id
}

export const isNewTopic = (id: string) => fresh.has(id)

/** Something was said in it, so it has a history now. */
export const topicUsed = (id: string) => void fresh.delete(id)

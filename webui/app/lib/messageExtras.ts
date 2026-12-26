import type { VizierAttachment } from '../api/frames'
import { chatChoicePayload, type ChatChoice } from './modelOverride'
import { referenceMetadata, type Reference } from './references'

/** What a person's message carries beside its words. */
export type MessageParts = {
    choice?: ChatChoice | null
    attachments?: object[] | VizierAttachment[]
    references?: Reference[]
}

/**
 * The same fields for a typed message and for a sentence said in a call: a part added here reaches
 * both. The client's own tools and notes join as the frame goes out (`withClientExtras`).
 */
export const messageExtras = ({ choice, attachments, references }: MessageParts) => ({
    ...chatChoicePayload(choice ?? null),
    metadata: referenceMetadata(references),
    ...(attachments?.length ? { attachments } : {}),
})

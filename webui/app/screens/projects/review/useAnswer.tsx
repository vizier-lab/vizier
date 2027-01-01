import { Button, Textarea } from '@vizier/design'
import { useState } from 'react'
import { attempt, useTellAgent } from '../useSpec'

const day = (at: number) => new Date(at).toLocaleDateString([], { day: 'numeric', month: 'short' })

/** Instead of the state's own words, where more is known. */
export const answerNote = (of: { state: string; at?: number; changed: boolean }) =>
    of.state === 'approved' && of.at ? `Approved ${day(of.at)}` : of.state === 'waiting' && of.changed ? 'Changed since you approved it' : undefined

/** The person's answer to something the agent made: approve it, or say what to change. */
export function useAnswer({ name, tellAgent, record }: { name: string; /** The message to the agent. */ tellAgent: (words: string) => string; /** Without words it is approved. */ record: (words?: string) => Promise<void> }) {
    const tell = useTellAgent()
    const [asking, setAsking] = useState(false)
    const [note, setNote] = useState('')
    const [busy, setBusy] = useState(false)
    const answer = async (words?: string) => {
        setBusy(true)
        await attempt(words ? 'Not asked' : 'Not approved', () => record(words))
        setBusy(false)
    }
    /** Nothing is recorded as asked unless the agent was told. */
    const change = async (words: string) => {
        if (!words || !tell(tellAgent(words))) return
        setAsking(false)
        setNote('')
        await answer(words)
    }
    return {
        busy,
        approve: () => void answer(),
        ask: () => setAsking(true),
        change: (words: string) => void change(words),
        form: asking && (
            <form
                className="flex flex-col gap-8"
                onSubmit={(e) => {
                    e.preventDefault()
                    void change(note.trim())
                }}
                onKeyDown={(e) => {
                    if (e.key !== 'Escape') return
                    e.stopPropagation()
                    setAsking(false)
                }}
            >
                <Textarea autoFocus rows={2} aria-label={`What should change in ${name}?`} placeholder="What should change?" value={note} onChange={(e) => setNote(e.target.value)} />
                <div className="flex justify-end gap-8">
                    <Button size="sm" variant="ghost" onClick={() => setAsking(false)}>
                        Cancel
                    </Button>
                    <Button size="sm" variant="primary" type="submit" disabled={!note.trim()}>
                        Send
                    </Button>
                </div>
            </form>
        ),
    }
}

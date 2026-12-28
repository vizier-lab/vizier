import type { ReactNode } from 'react'
import type { QuestionAnswerPayload, QuestionRefusal, Turn } from '../../api/frames'
import { QuestionCard } from '../../components/questions/QuestionCard'

/**
 * The question sets of one turn, drawn as cards after the text the agent wrote with them.
 * A card is the stored history entry: its state arrives
 * filled by the server, so it is the same after a reload, in a second tab and after a restart.
 */
export function renderQuestions(
    turn: Turn,
    refusals: Record<string, QuestionRefusal>,
    answer: (answer: QuestionAnswerPayload) => void
): ReactNode {
    const sets = turn.questions.flatMap((entry) => (entry.content.QuestionSet ? [entry.content.QuestionSet] : []))
    if (sets.length === 0) return null
    // Sets nobody answered are quiet lines, so they sit as close to the words as a line of work.
    const quiet = sets.every((set) => set.state === 'declined' || set.state === 'withdrawn')
    return (
        <div data-work={quiet || undefined} className="flex flex-col gap-10">
            {sets.map((set) => (
                <QuestionCard
                    key={set.set_id}
                    set={set}
                    refusal={refusals[set.set_id]}
                    onSubmit={answer}
                    onDecline={() => answer({ set_id: set.set_id, answers: [], declined: true })}
                />
            ))}
        </div>
    )
}

import { IslandAsk } from '@vizier/design'
import type { CompanionQuestion } from '../../api/transport'
import { askWords } from '../../lib/companion'

/** What the agent asks before it goes on. */
export function Asks({
    question,
    agentName,
    onAnswer,
    onStop,
}: {
    question: CompanionQuestion
    agentName: string
    onAnswer: (yes: boolean) => void
    onStop: () => void
}) {
    const { title, body, yes, no } = askWords(question, agentName)
    return (
        <IslandAsk
            title={title}
            yes={{ ...yes, onClick: () => onAnswer(true) }}
            no={{ ...no, onClick: () => onAnswer(false) }}
            other={question.kind === 'step' ? { label: 'Stop', onClick: onStop } : undefined}
        >
            {body}
        </IslandAsk>
    )
}

import { useEffect, useMemo, useRef, useState } from 'react'
import { AnsweredQuestions, ChoiceRow, ChoiceRows, ClosedQuestions, QuestionField, QuestionSetCard, TextField, Textarea } from '@vizier/design'
import type { Question, QuestionAnswerPayload, QuestionRefusal, QuestionSetEntry } from '../../api/frames'
import { type Draft, answerText, initialDraft, missingQuestions, toPayload } from '../../lib/questions'

export type {
    Question,
    QuestionAnswerPayload,
    QuestionOption,
    QuestionRefusal,
    QuestionSetEntry,
} from '../../api/frames'

/**
 * A question set in the conversation.
 *
 * Pending: every question in the agent's order, one submit and one dismiss. Answered: a short
 * read-only record of what was given, so a stale card can never be submitted again. Dismissed or
 * withdrawn: one quiet line.
 * Validation lives here as well as on the server: the server is authoritative, and a refusal comes
 * back naming the question, which is what the inline error shows.
 */
export function QuestionCard({
    set,
    onSubmit,
    onDecline,
    refusal,
    bare,
}: {
    set: QuestionSetEntry
    onSubmit: (answer: QuestionAnswerPayload) => void
    onDecline: () => void
    /** The server's latest refusal of this set's answer; the card names the question and keeps what was typed. */
    refusal?: QuestionRefusal
    /** Without its frame and title, inside something that has them. */
    bare?: boolean
}) {
    const [draft, setDraft] = useState<Draft>(() => initialDraft(set))
    const [errors, setErrors] = useState<Record<string, string>>({})
    const closed = set.state !== 'pending'
    const root = useRef<HTMLDivElement>(null)
    // A set can be drawn twice, in the conversation and above the message box; their fields stay apart.
    const uid = `${bare ? 'dock' : 'q'}-${set.set_id}`

    // The server's refusal lands on the question it names; one that names none is the card's own.
    const shownErrors = useMemo(() => {
        const merged = { ...errors }
        if (refusal?.questionId && !(refusal.questionId in merged)) merged[refusal.questionId] = refusal.message
        return merged
    }, [errors, refusal])
    const cardError = refusal && !refusal.questionId ? refusal.message : null

    // After a refused submission focus goes to the first problem, so a keyboard-only person lands
    // on what to fix instead of having to look for it.
    const firstProblem = set.questions.find((q) => shownErrors[q.id])?.id
    useEffect(() => {
        if (!firstProblem) return
        const target = root.current?.querySelector<HTMLElement>(`[data-question="${CSS.escape(firstProblem)}"] :is(input, textarea, button)`)
        target?.focus()
    }, [firstProblem, refusal])

    const missing = useMemo(() => missingQuestions(set, draft), [draft, set])

    function put(id: string, value: string | string[] | boolean) {
        setDraft((current) => ({ ...current, [id]: value }))
        setErrors((current) => {
            const next = { ...current }
            delete next[id]
            return next
        })
    }

    function toggle(id: string, value: string, limit: number | undefined) {
        const current = draft[id]
        const chosen = Array.isArray(current) ? current : []
        if (chosen.includes(value)) {
            put(id, chosen.filter((v) => v !== value))
            return
        }
        if (limit !== undefined && chosen.length >= limit) {
            setErrors((current) => ({ ...current, [id]: `Pick at most ${limit}.` }))
            return
        }
        put(id, [...chosen, value])
    }

    function submit() {
        if (missing.length > 0) {
            // Nothing is sent: the person is told which question is missing and their answers stay.
            const next: Record<string, string> = {}
            for (const id of missing) next[id] = 'Answer this to submit.'
            setErrors(next)
            return
        }
        onSubmit(toPayload(set, draft))
    }

    if (set.state === 'declined' || set.state === 'withdrawn')
        return (
            <ClosedQuestions
                title={set.title ?? set.questions[0]?.prompt ?? 'Questions'}
                state={set.state === 'declined' ? 'dismissed' : 'withdrawn'}
            />
        )
    if (closed)
        return (
            <AnsweredQuestions
                title={set.title}
                byline={set.answerer ? `Answered by ${set.answerer}` : 'Answered'}
                rows={set.questions.map((q) => ({ key: q.id, prompt: q.prompt, answer: answerText(set, q) }))}
            />
        )

    const field = (question: Question) => {
        const id = `${uid}-${question.id}`
        const value = draft[question.id]
        if (question.type === 'text') {
            const text = typeof value === 'string' ? value : ''
            return question.multiline ? (
                <Textarea id={id} value={text} placeholder={question.placeholder} onChange={(e) => put(question.id, e.target.value)} />
            ) : (
                <TextField id={id} value={text} placeholder={question.placeholder} onChange={(e) => put(question.id, e.target.value)} />
            )
        }
        if (question.type === 'confirm')
            return (
                <ChoiceRows pair>
                    <ChoiceRow kind="radio" name={id} label={question.yes_label ?? 'Yes'} checked={value === true} onChange={() => put(question.id, true)} />
                    <ChoiceRow kind="radio" name={id} label={question.no_label ?? 'No'} checked={value === false} onChange={() => put(question.id, false)} />
                </ChoiceRows>
            )
        return (
            <ChoiceRows>
                {(question.options ?? []).map((option) =>
                    question.type === 'choice' ? (
                        <ChoiceRow
                            key={option.value}
                            kind="radio"
                            name={id}
                            label={option.label}
                            description={option.description}
                            checked={value === option.value}
                            onChange={() => put(question.id, option.value)}
                        />
                    ) : (
                        <ChoiceRow
                            key={option.value}
                            kind="check"
                            label={option.label}
                            description={option.description}
                            checked={Array.isArray(value) && value.includes(option.value)}
                            onChange={() => toggle(question.id, option.value, question.max_selections)}
                        />
                    )
                )}
            </ChoiceRows>
        )
    }

    return (
        <div ref={root}>
            <QuestionSetCard
                bare={bare}
                title={set.title}
                description={set.description}
                error={cardError}
                submitLabel={set.submit_label}
                dismissLabel={set.dismiss_label}
                onSubmit={submit}
                onDismiss={onDecline}
                remaining={missing.length > 0 ? `${missing.length} left` : undefined}
            >
                {set.questions.map((question) => (
                    <QuestionField
                        key={question.id}
                        data-question={question.id}
                        prompt={question.prompt}
                        htmlFor={question.type === 'text' ? `${uid}-${question.id}` : undefined}
                        optional={question.optional}
                        help={question.help}
                        error={shownErrors[question.id]}
                    >
                        {field(question)}
                    </QuestionField>
                ))}
            </QuestionSetCard>
        </div>
    )
}

import { ActivityTrail, AgentHeader, AgentName, AgentReply, Button } from '@vizier/design'
import { useEffect, useReducer, useRef } from 'react'
import { ApiError } from '../../api/client'
import { askSideChat } from '../../api/endpoints/chat'
import { initialSideChat, mapAskError, refusal, sideChatReducer, type SideChatTurn } from '../../lib/sideChat'
import { useThinkingWord } from '../../lib/thinkingWords'
import { Markdown } from '../shared/Markdown'

/**
 * `/btw`'s one question and its answer. Held by the chat, not by the panel that shows it, so
 * folding the panel away or looking at another pill keeps it. Closing the side chat or leaving
 * the conversation discards it, and an ask still in flight is aborted so a late answer never
 * shows beside the next one.
 */
export function useSideAsk(
    /** The side chat that is up, if any. `id` changes with each `/btw`. */
    aside: { id: string; question?: string } | null,
    agentId: string,
    channelId: string,
    topicId: string
) {
    const [state, dispatch] = useReducer(sideChatReducer, initialSideChat)
    const controller = useRef<AbortController | null>(null)
    const question = aside?.question?.trim() ?? ''
    // A question the server would refuse is said so, without a request.
    const problem = question ? refusal(question) : null
    const turn = state.turns[0]

    const run = (text: string) => {
        controller.current?.abort()
        const own = new AbortController()
        controller.current = own
        askSideChat(agentId, { channel_id: channelId, topic_id: topicId, question: text, turns: [] }, own.signal)
            .then((res) => {
                if (!own.signal.aborted) dispatch({ type: 'answered', index: 0, answer: res.answer })
            })
            .catch((e: unknown) => {
                if (own.signal.aborted) return
                const err = e instanceof ApiError ? e : undefined
                dispatch({ type: 'failed', index: 0, ...mapAskError(err?.status, err?.message ?? '') })
            })
    }

    useEffect(() => {
        if (!question || problem) return
        dispatch({ type: 'ask', question })
        run(question)
        return () => {
            controller.current?.abort()
            controller.current = null
            dispatch({ type: 'reset' })
        }
        // eslint-disable-next-line react-hooks/exhaustive-deps
    }, [aside?.id, agentId, topicId])

    return {
        turn,
        problem,
        pending: !!question && !problem && turn?.answer == null && !turn?.error,
        retry: () => {
            if (!turn) return
            dispatch({ type: 'retry', index: 0 })
            run(turn.question)
        },
    }
}

type Props = {
    agentId: string
    agentName: string
    /** The agent's uploaded picture, in place of its sigil. */
    agentImage?: string
    /** The model the agent answers with, shown read-only. */
    modelName?: string
    /** The question typed after `/btw`. */
    question?: string
    turn?: SideChatTurn
    /** Why the question can't be asked. */
    problem?: string | null
    onRetry?: () => void
}

/**
 * The question and the agent's answer in the conversation's own message style, drawn inside the
 * composer's status panel, which names it, closes it and scrolls. It has no input of its own:
 * another question is another `/btw`.
 */
export function SideChatPanel({ agentId, agentName, agentImage, modelName, question, turn, problem, onRetry }: Props) {
    // Waiting on the answer: the line says what the agent is doing, and changes as it waits.
    const word = useThinkingWord(!problem && turn?.answer == null && !turn?.error)
    return (
        <div className="flex flex-col">
            {question?.trim() && (
                <p className="mt-6 line-clamp-4 max-w-[80%] self-end rounded-lg bg-raised px-12 py-8 type-ui text-fg [overflow-wrap:anywhere]">
                    {question.trim()}
                </p>
            )}
            <div className="flex flex-col gap-10 py-12">
                <AgentHeader agentId={agentId} name={agentName} image={agentImage} time={modelName} />
                {problem ? (
                    <p className="text-sm text-fg">{problem}</p>
                ) : turn?.answer != null ? (
                    <AgentReply>
                        <Markdown entities={agentId}>{turn.answer}</Markdown>
                    </AgentReply>
                ) : turn?.error ? (
                    <AgentReply
                        state="failed"
                        error={
                            <span className="flex items-center gap-8">
                                {turn.error.message}
                                {turn.error.retryable && (
                                    <Button size="sm" variant="secondary" onClick={onRetry}>
                                        Retry
                                    </Button>
                                )}
                            </span>
                        }
                    >
                        <span />
                    </AgentReply>
                ) : (
                    <div role="status">
                        <ActivityTrail state="live" agentId={agentId} agentName={<AgentName agentId={agentId}>{agentName}</AgentName>} title={`is ${word}`} />
                    </div>
                )}
            </div>
        </div>
    )
}

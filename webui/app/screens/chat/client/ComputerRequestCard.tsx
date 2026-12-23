import { WindowRequest } from '@vizier/design'
import type { ClientCallView } from '../../../api/frames'
import { transport } from '../../../api/transport'
import type { ClientCallContext } from '../../../lib/clientTools'
import type { RequestState } from '../../../lib/clientTools/computer'
import { DECLINED_ANSWER } from '../../../lib/companion'
import { useAgents } from '../../../stores/agents'
import { toast } from '../../../stores/toasts'

/** The agent asked to see a window. Choosing one opens the island, which answers the agent. */
export function ComputerRequestCard({ call, ctx }: { call: ClientCallView; ctx: ClientCallContext }) {
    const name = useAgents((s) => s.agents.find((a) => a.agent_id === ctx.agentId)?.name) ?? ctx.agentId
    const { answer, windows } = (call.state ?? {}) as RequestState
    const companion = transport.desktop?.companion
    const outcome =
        answer === 'shared' ? `Shared ${windows?.join(', ') ?? 'a window'}.` : answer === 'declined' ? 'Not shared.' : companion ? undefined : 'Answer it in the desktop app.'
    return (
        <WindowRequest
            agent={{ agentId: ctx.agentId, name }}
            reason={typeof call.args.reason === 'string' ? call.args.reason : ''}
            outcome={outcome}
            onChoose={
                companion &&
                (() =>
                    void companion
                        .open({ agent_id: ctx.agentId, topic_id: ctx.topicId })
                        .catch(() => toast.error('Companion mode didn’t open')))
            }
            onDecline={
                companion &&
                (() => {
                    ctx.saveState({ answer: 'declined' } satisfies RequestState)
                    ctx.sendEvent(DECLINED_ANSWER)
                })
            }
        />
    )
}

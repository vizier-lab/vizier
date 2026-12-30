import { AgentName, Notice, TextLink } from '@vizier/design'
import type { NoticeProps } from '@vizier/design'

type Props = {
    kind: string
    message: string
    agentName: string
    agentId: string
    onRetry?: () => void
    configHref: string
    providersHref: string
    healthHref: string
}

/** Why a message was not sent, with its words so they are not lost. */
export function unsentMessage({ reason, text }: { reason: string; text: string }): string {
    const why = `${reason.charAt(0).toUpperCase()}${reason.slice(1).replace(/\.$/, '')}.`
    return text ? `${why} You wrote: “${text}”` : why
}

/** Each error kind as the Chat states sheet draws it: its tone, its words, its actions. */
export function ErrorNotice({ kind, message, agentName, agentId, onRetry, configHref, providersHref, healthHref }: Props) {
    let tone: NoticeProps['tone'] = 'failed'
    const who = <AgentName agentId={agentId}>{agentName}</AgentName>
    let title: React.ReactNode = <>{who} couldn&apos;t answer</>
    let actions: React.ReactNode = onRetry ? <TextLink onClick={onRetry}>Retry</TextLink> : undefined

    switch (kind) {
        case 'rate_limited':
            tone = 'retrying'
            title = 'The provider is rate limiting this agent'
            actions = (
                <>
                    {onRetry && <TextLink onClick={onRetry}>Retry</TextLink>}
                    <TextLink href={configHref}>Switch model</TextLink>
                </>
            )
            break
        case 'provider_unavailable':
            title = "The provider isn't answering"
            actions = (
                <>
                    {onRetry && <TextLink onClick={onRetry}>Retry</TextLink>}
                    <TextLink href={configHref}>Switch model</TextLink>
                    <TextLink href={providersHref} arrow="forward">Open Providers</TextLink>
                </>
            )
            break
        case 'agent_unavailable':
            title = <>{who} is not running</>
            actions = (
                <>
                    {onRetry && <TextLink onClick={onRetry}>Retry</TextLink>}
                    <TextLink href={healthHref} arrow="forward">Open agent health</TextLink>
                </>
            )
            break
        case 'model_not_allowed':
            title = 'This model is not allowed for you'
            actions = (
                <>
                    <TextLink href={configHref}>Choose another model</TextLink>
                    <TextLink href={providersHref} arrow="forward">Open Providers</TextLink>
                </>
            )
            break
        case 'not_sent':
            title = 'Message not sent'
            break
        case 'tool_timeout':
            title = 'A tool took too long'
            break
        case 'prompt_timeout':
            title = <>{who} took too long to answer</>
            break
    }

    return (
        <Notice tone={tone} title={title} marker="dot" actions={actions}>
            {message}
        </Notice>
    )
}

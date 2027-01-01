import { RemotePanel, TextLink, type ComposerRemote } from '@vizier/design'
import { useEffect, useState, type ReactNode } from 'react'
import { useNavigate } from 'react-router'
import { isDesktop, transport } from '../../api/transport'
import { deviceTools } from '../../lib/clientTools'
import { useAgentAccess } from '../../stores/agentAccess'
import { topicKey } from '../../stores/connection'
import { useRemote, type TurnOnResult } from '../../stores/remote'

type Refusal = Extract<TurnOnResult, { ok: false }>

function refusalWords({ reason, message }: Refusal): string {
    if (reason === 'no_tools') return 'This agent has no tool here that your other devices could use.'
    if (reason === 'offline') return 'Remote mode didn’t turn on: the server didn’t answer. Try again.'
    return `Remote mode didn’t turn on${message ? `: ${message}` : '. Try again.'}`
}

/** Why other devices can't reach this computer's own workspace; null when they can, or on a server account. */
function useUnreachable(open: boolean): string | null {
    const [why, setWhy] = useState<string | null>(null)
    useEffect(() => {
        if (!open || transport.authMode !== 'desktop') return setWhy(null)
        let gone = false
        void transport.desktop?.settingsGet().then(
            ({ web_access: web }) => {
                if (gone) return
                setWhy(!web.enabled ? 'web access is off.' : !web.allow_network ? 'web access is open to this computer only.' : null)
            },
            () => {}
        )
        return () => {
            gone = true
        }
    }, [open])
    return why
}

/**
 * The message box's button that lends this computer's tools to the conversation on the person's
 * other devices. Only the desktop app has one, and only for an agent with such a tool.
 */
export function useRemoteToggle(agentId: string, topicId?: string): ComposerRemote | undefined {
    // What this device offers follows what the person lets agents use here.
    useAgentAccess((s) => s.browser)
    const key = topicId ? topicKey(agentId, topicId) : ''
    const hosted = useRemote((s) => s.hosted[key])
    const seen = useRemote((s) => s.seen[key])
    const maySleep = useRemote((s) => !!s.sleepReason)
    const [open, setOpen] = useState(false)
    const [refusal, setRefusal] = useState<Refusal | null>(null)
    const navigate = useNavigate()
    const unreachable = useUnreachable(open)

    useEffect(() => {
        setOpen(false)
        setRefusal(null)
    }, [key])

    if (!isDesktop || !topicId) return undefined
    const tools = deviceTools(agentId, key)
    if (!hosted && !tools.some((tool) => tool.remote)) return undefined

    const close = () => {
        setOpen(false)
        setRefusal(null)
    }
    const turnOn = async (replace = false) => {
        if (!replace) setRefusal(null)
        const result = await useRemote.getState().turnOn(agentId, topicId, replace)
        setRefusal(result.ok ? null : result)
    }
    const on = !!hosted && hosted.state !== 'turning_on'
    const taken = refusal?.reason === 'taken'

    const notes: ReactNode[] = []
    if (refusal && !taken) notes.push(refusalWords(refusal))
    if (hosted?.state === 'reconnecting') notes.push('Reconnecting to the server. Your other devices can’t use this computer until it is back.')
    if (unreachable)
        notes.push(
            <>
                Your other devices can’t reach this computer: {unreachable}{' '}
                <TextLink onClick={() => navigate('/settings/desktop')}>Open web access</TextLink>
            </>
        )

    return {
        on,
        open,
        onToggle: () => (open ? close() : setOpen(true)),
        onClose: close,
        panel: (
            <RemotePanel
                on={on}
                busy={hosted?.state === 'turning_on'}
                tools={tools}
                takenBy={taken && !on ? (seen?.name ?? 'another computer') : undefined}
                notes={notes}
                maySleep={maySleep}
                onTurnOn={() => void turnOn()}
                onReplace={() => void turnOn(true)}
                onTurnOff={() => void useRemote.getState().turnOff(agentId, topicId)}
                onClose={close}
            />
        ),
    }
}

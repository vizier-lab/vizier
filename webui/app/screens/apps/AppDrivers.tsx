// The driver picker, from the agent's name at the top of an app's chat: every agent the person
// may use.

import { DriverPicker, Floating, Sigil, Skeleton, useDismiss } from '@vizier/design'
import { useEffect, useRef, useState, type RefObject } from 'react'
import { appDrivers, type AppDriverOption } from '../../api/endpoints/apps'
import { assetSrc } from '../../lib/fileUrls'
import { useAgents } from '../../stores/agents'
import { useApps } from '../../stores/apps'
import { toast } from '../../stores/toasts'

type Props = {
    appId: string
    /** The driver's name at the top of the chat. */
    anchor: RefObject<HTMLElement | null>
    onClose: () => void
}

export function AppDrivers({ appId, anchor, onClose }: Props) {
    const panel = useRef<HTMLDivElement>(null)
    const agents = useAgents((s) => s.agents)
    const setDriver = useApps((s) => s.setDriver)
    const [options, setOptions] = useState<AppDriverOption[] | null>(null)
    const [failed, setFailed] = useState<string | null>(null)
    const [busy, setBusy] = useState<string | null>(null)
    useDismiss(true, onClose, panel, anchor)

    useEffect(() => {
        let alive = true
        appDrivers(appId)
            .then((list) => alive && setOptions(list ?? []))
            .catch((e: unknown) => alive && setFailed(e instanceof Error ? e.message : String(e)))
        return () => {
            alive = false
        }
    }, [appId])

    useEffect(() => {
        if (!options) return
        panel.current?.querySelector<HTMLElement>('button')?.focus()
    }, [options])

    const use = (agentId: string) => {
        setBusy(agentId)
        // The app's page moves to the new driver's conversation by itself.
        setDriver(appId, agentId)
            .then(onClose)
            .catch((e: unknown) => {
                toast.error("Couldn't switch the driver", e instanceof Error ? e.message : undefined)
                setBusy(null)
            })
    }

    return (
        <Floating anchor={anchor} width={344} ref={panel} className="overflow-y-auto rounded-lg border border-border-strong surface-float shadow-popover">
            <div
                role="dialog"
                aria-label="Driver"
                onKeyDown={(e) => {
                    if (e.key !== 'Escape') return
                    // On a phone the picker is over the chat sheet: Escape closes the picker alone.
                    e.preventDefault()
                    anchor.current?.querySelector<HTMLElement>('[aria-haspopup="dialog"]')?.focus()
                }}
            >
                {failed ? (
                    <p role="alert" className="m-0 px-16 py-12 type-small text-failed-text">
                        Couldn&apos;t load the agents: {failed}
                    </p>
                ) : !options ? (
                    <div className="p-16" aria-busy="true">
                        <Skeleton variant="lines" lines={5} />
                    </div>
                ) : (
                    <DriverPicker
                        busy={busy}
                        onUse={use}
                        choices={options.map((option) => ({
                            id: option.agent_id,
                            name: option.name,
                            sigil: (
                                <Sigil
                                    size="xs"
                                    agentId={option.agent_id}
                                    image={assetSrc(agents.find((a) => a.agent_id === option.agent_id)?.avatar_url)}
                                />
                            ),
                            current: option.current,
                        }))}
                    />
                )}
            </div>
        </Floating>
    )
}

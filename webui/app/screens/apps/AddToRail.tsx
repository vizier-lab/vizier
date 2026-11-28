// "Add to rail" on a page drawn in a conversation (spec 071 frame B): only the person puts an app
// on their rail, so it asks first. Shown only where the instance has apps.

import { Button, Floating, useDismiss } from '@vizier/design'
import { useEffect, useRef, useState } from 'react'
import { CHANNEL } from '../../api/endpoints/chat'
import { useAgents } from '../../stores/agents'
import { useApps } from '../../stores/apps'
import { useCapabilities } from '../../stores/capabilities'
import { toast } from '../../stores/toasts'

type Props = {
    agentId: string
    topicId: string
    channel: string
    pageId: string
    version: number
    title: string
}

export function AddToRail({ agentId, topicId, channel, pageId, version, title }: Props) {
    const appsOn = useCapabilities((s) => s.apps)
    const driver = useAgents((s) => s.agents.find((a) => a.agent_id === agentId)?.name) ?? agentId
    const [open, setOpen] = useState(false)
    const [adding, setAdding] = useState(false)
    const anchor = useRef<HTMLSpanElement>(null)
    const panel = useRef<HTMLDivElement>(null)
    const propose = useApps((s) => s.propose)
    const close = () => {
        setOpen(false)
        propose(null)
    }
    useDismiss(open, close, panel, anchor)
    // A ghost left behind by a page that went away would stay on the rail.
    useEffect(() => () => propose(null), [propose])

    // A person's own conversations: an app's own page is on the rail already.
    if (!appsOn || !(channel === CHANNEL || channel.startsWith('project__'))) return null

    const add = () => {
        setAdding(true)
        useApps
            .getState()
            .addFromPage({ agent_id: agentId, channel_id: channel, topic_id: topicId, page_id: pageId, version })
            .then((app) => {
                close()
                toast.success(`${app.name} is on your rail`)
            })
            .catch((e: unknown) => toast.error("Couldn't add it to your rail", e instanceof Error ? e.message : undefined))
            .finally(() => setAdding(false))
    }

    return (
        <span ref={anchor} className="inline-flex">
            <Button
                variant="primary"
                size="sm"
                icon="pin"
                aria-haspopup="dialog"
                aria-expanded={open}
                onClick={() => {
                    if (open) return close()
                    setOpen(true)
                    propose({ name: title })
                }}
            >
                Add to rail
            </Button>
            {open && (
                <Floating anchor={anchor} align="end" width={280}>
                    <div
                        ref={panel}
                        role="dialog"
                        aria-label={`Add ${title} to your rail`}
                        className="flex flex-col gap-10 rounded-lg border border-border-strong surface-float p-14 shadow-popover"
                    >
                        <span className="type-ui-medium text-fg">Add {title} to your rail?</span>
                        <p className="m-0 type-small text-muted">
                            It keeps its own data and its own conversation with {driver}. You can remove it any time.
                        </p>
                        <div className="flex justify-end gap-8">
                            <Button size="sm" onClick={close}>
                                Not now
                            </Button>
                            <Button size="sm" variant="primary" loading={adding} onClick={add}>
                                Add
                            </Button>
                        </div>
                    </div>
                </Floating>
            )}
        </span>
    )
}

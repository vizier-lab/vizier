// "Add to rail" on a page drawn in a conversation (spec 071 frame B): only the person puts an app
// on their rail, and names it first. Shown only where the instance has apps.

import { Button } from '@vizier/design'
import { useEffect } from 'react'
import { CHANNEL } from '../../api/endpoints/chat'
import { useApps } from '../../stores/apps'
import { useCapabilities } from '../../stores/capabilities'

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
    const open = useApps((s) => s.naming?.page?.page_id === pageId)
    const name = useApps((s) => s.name)
    // A dialog for a page that went away would add what is no longer shown.
    useEffect(
        () => () => {
            if (useApps.getState().naming?.page?.page_id === pageId) name(null)
        },
        [pageId, name]
    )

    // A person's own conversations: an app's own page is on the rail already.
    if (!appsOn || !(channel === CHANNEL || channel.startsWith('project__'))) return null

    return (
        <Button
            variant="primary"
            size="sm"
            icon="pin"
            aria-haspopup="dialog"
            aria-expanded={open}
            onClick={() =>
                name({
                    title,
                    page: { agent_id: agentId, channel_id: channel, topic_id: topicId, page_id: pageId, version },
                })
            }
        >
            Add to rail
        </Button>
    )
}

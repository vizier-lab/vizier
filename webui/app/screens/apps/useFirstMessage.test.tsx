// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { beforeEach, describe, expect, it, vi } from 'vitest'

const send = vi.fn(() => true)
const setText = vi.fn()
let connection: string | undefined

vi.mock('../../api/endpoints/chat', () => ({ sideChannel: (id: string) => `vizier-webui-${id}` }))
vi.mock('../../stores/turns', () => ({ useTurns: { getState: () => ({ send }) } }))
vi.mock('../../stores/chatDrafts', () => ({ draftKey: (...parts: string[]) => parts.join('.'), useDrafts: { getState: () => ({ setText }) } }))
vi.mock('../../stores/connection', () => ({ topicKey: () => 'key', useConnection: (pick: (s: unknown) => unknown) => pick({ state: { key: connection } }) }))
vi.mock('../../stores/session', () => ({ useSession: (pick: (s: unknown) => unknown) => pick({ user: { user_id: 'u' } }) }))

import { appFirstMessage } from '../../stores/appFirstMessage'
import { useFirstMessage } from './useFirstMessage'

function Chat({ offered }: { offered: boolean | null }) {
    useFirstMessage({ appId: 'ap_1', agentId: 'scout', topicId: 't', offered })
    return null
}
let root: Root
const draw = (offered: boolean | null) => act(() => root.render(<Chat offered={offered} />))
const leave = () => act(() => root.unmount())

describe('the first message of a new app', () => {
    beforeEach(() => {
        ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
        vi.clearAllMocks()
        connection = undefined
        root = createRoot(document.createElement('div'))
        appFirstMessage.put({ appId: 'ap_1', text: 'Track my spending', attachments: [], spoken: false })
    })

    it('goes out once the tools are offered and the chat is connected', () => {
        draw(null)
        connection = 'open'
        draw(null)
        expect(send).not.toHaveBeenCalled()
        draw(true)
        draw(true)
        leave()
        expect(send).toHaveBeenCalledTimes(1)
        expect(send).toHaveBeenCalledWith('scout', 't', 'Track my spending', [], false)
        expect(setText).not.toHaveBeenCalled()
    })

    it('is left in the box when the tools could not be offered', () => {
        draw(false)
        expect(send).not.toHaveBeenCalled()
        expect(setText).toHaveBeenCalledWith('u.scout.vizier-webui-ap_1.t', 'Track my spending')
    })

    it('is left in the box when the app is left before it went', () => {
        draw(true)
        leave()
        expect(setText).toHaveBeenCalledWith('u.scout.vizier-webui-ap_1.t', 'Track my spending')
    })
})

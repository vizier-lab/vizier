// @vitest-environment happy-dom
import { MotionGlobalConfig } from 'motion/react'
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import type { CompanionStatus, DesktopCompanion } from '../../api/transport'
import { useAgents } from '../../stores/agents'
import { useSession } from '../../stores/session'
import { useTurns } from '../../stores/turns'
import { Talk } from './Talk'

// Unmounting mid-animation cancels it, which happy-dom reports as an unhandled rejection.
MotionGlobalConfig.skipAnimations = true

const model = (id: string, name: string) => ({ id, name, caps: { effort: [] } })
vi.mock('../../lib/catalogue', () => ({
    loadProviders: async () => ['venice', 'anthropic'].map((id) => ({ id, name: id, dialect: 'openai', kind: 'cloud', connection: { status: 'connected' } })),
    loadModels: async (id: string) => (id === 'venice' ? [model('glm-5', 'GLM 5'), model('llama-4', 'Llama 4')] : [model('opus', 'Opus')]),
    logoOf: () => ({}),
}))
vi.mock('../../lib/access', async (original) => ({ ...(await original<object>()), useAgentAllows: () => true }))
vi.mock('../../api/endpoints/agents', async (original) => ({ ...(await original<object>()), getAgent: async () => ({ stt: false, tts: false }) }))
vi.mock('../../api/endpoints/chat', async (original) => ({ ...(await original<object>()), topicDetail: async () => ({ title: 'A chat' }) }))
vi.mock('../chat/useLiveVoice', () => ({ useLiveVoice: () => ({ state: null }) }))

const companion = {
    abilities: vi.fn(async () => ({ borrow: { state: 'yes' }, place: { state: 'yes' } })),
    size: vi.fn(async () => {}),
    end: vi.fn(async () => {}),
    hide: vi.fn(async () => {}),
}
const status = { shared: [{ kind: 'window', app: 'Numbers', title: 'Budget' }], visible: true, marks: 0 } as unknown as Extract<CompanionStatus, { open: true }>

let host: HTMLDivElement
let root: Root
const button = (name: string) => host.querySelector<HTMLButtonElement>(`button[aria-label^="${name}"]`)!
const click = (el: HTMLElement) => act(async () => el.click())
const listed = () => [...host.querySelectorAll('[aria-label="Chat model"] [role="option"]')].map((el) => el.textContent)
const settled = () => vi.waitFor(() => expect(host.querySelector('[data-composer-panel]')).toBeNull())

beforeEach(async () => {
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    vi.clearAllMocks()
    vi.stubGlobal('localStorage', { getItem: () => null, setItem: () => {}, removeItem: () => {} })
    useTurns.setState({ open: async () => {}, close: () => {} } as never)
    useSession.setState({ user: { user_id: 'ana' } as never })
    useAgents.setState({ health: { linus: { state: 'running', model: { provider: 'venice', model: 'glm-5', context_window: 1000 } } } } as never)
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
    await act(async () =>
        root.render(
            <Talk companion={companion as unknown as DesktopCompanion} status={status} agent={{ agentId: 'linus', name: 'linus' }} topicId="t" agents={[]} onAgent={() => {}} onTopic={() => {}} />
        )
    )
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
    vi.unstubAllGlobals()
})

it('opens the models under the message box, which stays, and names the one chosen', async () => {
    await click(button('Model: GLM 5'))
    expect(host.querySelector('[data-message-field]')!.closest('[hidden]')).toBeNull()
    expect(listed()).toEqual(['GLM 5Agent default', 'Llama 4'])

    await click(host.querySelectorAll<HTMLElement>('[role="option"]')[1])
    expect(button('Model: Llama 4').getAttribute('aria-expanded')).toBe('true')
})

it('goes back from the models without ending companion mode', async () => {
    await click(button('Model:'))
    const back = button('Back')
    // The press closes them, and the click that follows it must not reach the button that ends it all.
    await act(async () => void back.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true })))
    expect(back.isConnected).toBe(false)
    await settled()

    await click(button('Model:'))
    await act(async () => void document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })))
    expect(button('Model:').getAttribute('aria-expanded')).toBe('false')
    expect(companion.end).not.toHaveBeenCalled()
})

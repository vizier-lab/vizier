// @vitest-environment happy-dom
import { act } from 'react'
import { createRoot, type Root } from 'react-dom/client'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'

const accounts = vi.hoisted(() => ({ probe: vi.fn(), add: vi.fn() }))
vi.mock('../../api/transport', async (actual) => ({
    ...(await actual<typeof import('../../api/transport')>()),
    transport: { authMode: 'desktop', desktop: { accounts } },
}))

import { hostOf, ServerSteps } from './ServerSteps'

const ok = (over: Record<string, unknown> = {}) => ({
    ok: true,
    base_url: 'https://team.example.com',
    version: '0.35.0',
    api_version: { major: 1, minor: 2 },
    insecure_http: false,
    apps: false,
    features: [],
    ...over,
})

let host: HTMLDivElement
let root: Root
const done = vi.fn()
const answers: unknown[] = []

beforeEach(() => {
    vi.clearAllMocks()
    answers.length = 0
    Object.defineProperty(Element.prototype, 'animate', { value: undefined, configurable: true })
    ;(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true
    host = document.body.appendChild(document.createElement('div'))
    root = createRoot(host)
    act(() => root.render(<ServerSteps onBack={() => {}} onDone={done} onAnswer={(a, r) => answers.push(a ?? r)} />))
})
afterEach(() => {
    act(() => root.unmount())
    host.remove()
})

const text = () => host.textContent ?? ''

async function type(label: string, value: string) {
    const input = [...host.querySelectorAll('label')].find((l) => l.textContent?.startsWith(label))?.querySelector('input')
        ?? (host.querySelector(`input[autocomplete="${label}"]`) as HTMLInputElement)
    if (!input) throw new Error(`no field ${label}`)
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!
    await act(async () => {
        set.call(input, value)
        input.dispatchEvent(new Event('input', { bubbles: true }))
    })
}

async function press(name: string) {
    const button = [...host.querySelectorAll('button')].find((b) => b.textContent?.trim() === name)
    if (!button) throw new Error(`no button ${name} in: ${text()}`)
    await act(async () => {
        button.click()
    })
}

async function submit() {
    await act(async () => {
        host.querySelector('form')!.requestSubmit()
    })
}

describe('adding a server', () => {
    it('goes from the address to sign-in and adds the account', async () => {
        accounts.probe.mockResolvedValue(ok())
        accounts.add.mockResolvedValue({})
        await type('url', 'team.example.com')
        await submit()
        expect(accounts.probe).toHaveBeenCalledWith('team.example.com')
        expect(text()).toContain('Vizier 0.35.0 · API 1.2')
        await type('username', 'sam')
        await type('current-password', 'pw')
        await submit()
        expect(accounts.add).toHaveBeenCalledWith({ baseUrl: 'https://team.example.com', username: 'sam', password: 'pw', trustSha256: undefined, allowInsecureHttp: undefined })
        expect(done).toHaveBeenCalled()
    })

    it('says under the field when nothing answered, and above it when the server is too old', async () => {
        accounts.probe.mockResolvedValueOnce({ ok: false, code: 'unreachable', message: 'Nothing answered at nowhere.lan.' })
        await type('url', 'nowhere.lan')
        await submit()
        expect(host.querySelector('input[aria-invalid="true"]')).not.toBeNull()
        expect(text()).toContain('Nothing answered at nowhere.lan.')

        accounts.probe.mockResolvedValueOnce({ ok: false, code: 'incompatible_server', message: 'old.lan runs Vizier 0.21; this app needs a newer one.' })
        await type('url', 'old.lan')
        await submit()
        expect(text()).toContain('This server can’t be used with this app')
        expect(host.querySelector('input[aria-invalid="true"]')).toBeNull()
    })

    it('warns about plain HTTP before asking for a password', async () => {
        accounts.probe.mockResolvedValue(ok({ base_url: 'http://home.lan:9999', insecure_http: true }))
        accounts.add.mockResolvedValue({})
        await type('url', 'http://home.lan:9999')
        await submit()
        expect(text()).toContain('doesn’t use HTTPS')
        await press('Continue without HTTPS')
        await type('username', 'sam')
        await type('current-password', 'pw')
        await submit()
        expect(accounts.add.mock.calls[0][0]).toMatchObject({ allowInsecureHttp: true })
    })

    it('asks about an untrusted certificate and signs in trusting it', async () => {
        const certificate = { sha256: 'AB:CD', subject: 'home.lan', issuer: 'home.lan', self_signed: true, not_after: '2030-01-01' }
        accounts.probe.mockResolvedValue({ ok: false, code: 'certificate_untrusted', message: 'untrusted', certificate })
        accounts.add.mockResolvedValue({})
        await type('url', 'home.lan')
        await submit()
        expect(text()).toContain('Trust this certificate?')
        await press('Trust and continue')
        expect(answers.at(-1)).toMatchObject({ ok: true })
        await type('username', 'sam')
        await type('current-password', 'pw')
        await submit()
        expect(accounts.add.mock.calls[0][0]).toMatchObject({ baseUrl: 'https://home.lan', trustSha256: 'AB:CD' })
    })

    it('goes back from sign-in to the address it asked', async () => {
        accounts.probe.mockResolvedValue(ok())
        await type('url', 'team.example.com')
        await submit()
        await press('Back')
        expect(host.querySelector<HTMLInputElement>('input[autocomplete="url"]')?.value).toBe('team.example.com')
        expect(answers.at(-1)).toBeNull()
    })

    it('keeps the server’s own refusal', async () => {
        accounts.probe.mockResolvedValue(ok())
        accounts.add.mockRejectedValue({ code: 'invalid_credentials', message: 'Wrong username or password.' })
        await type('url', 'team.example.com')
        await submit()
        await type('username', 'sam')
        await type('current-password', 'nope')
        await submit()
        expect(text()).toContain('Wrong username or password.')
        expect(done).not.toHaveBeenCalled()
    })
})

it('names a host as people say it', () => {
    expect(hostOf('https://team.example.com/api/v1')).toBe('team.example.com')
    expect(hostOf(' home.lan:9999 ')).toBe('home.lan:9999')
})

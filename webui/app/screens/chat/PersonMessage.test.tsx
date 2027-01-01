import { renderToString } from 'react-dom/server'
import { describe, expect, it, vi } from 'vitest'

// Drawn without a browser, where a store only shows its first state.
const known: Record<string, object | null> = { 'id-new': { user_id: 'id-new', username: 'rin', name: 'Rin the Second' }, 'id-gone': null }
const user = { user_id: 'id-me', username: 'danu', name: 'Danu', role_name: 'Member', permissions: [] }
vi.mock('../../stores/people', () => ({ usePerson: (id?: string) => (id ? known[id] : undefined) }))
vi.mock('../../stores/session', () => ({ useSession: (pick: (s: object) => unknown) => pick({ user }) }))

import { PersonMessage } from './PersonMessage'

const shown = (props: Parameters<typeof PersonMessage>[0]) => renderToString(<PersonMessage {...props}>hi</PersonMessage>)

describe('who a message is from', () => {
    it('is the account that sent it, by its current name', () => {
        const html = shown({ account: 'id-new', username: 'rin', name: 'rin' })
        expect(html).toContain('Rin the Second')
        expect(html).toContain('data-person="id-new"')
    })
    it('is never another account that has the username now', () => {
        const html = shown({ account: 'id-gone', username: 'rin' })
        expect(html).not.toContain('Rin the Second')
        expect(html).not.toContain('data-person')
        expect(html).toContain('>rin<')
    })
    it('is only the stored name when no account is known', () => {
        const html = shown({ username: '55120', name: 'Kai', sender: 'unregistered' })
        expect(html).toContain('Kai')
        expect(html).not.toContain('data-person')
    })
    it('stays "You" for your own', () => {
        const html = shown({ account: 'id-me', own: true, username: 'danu' })
        expect(html).toContain('>You<')
        expect(html).toContain('data-person="id-me"')
    })
})

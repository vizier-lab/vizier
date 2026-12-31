import { renderToStaticMarkup } from 'react-dom/server'
import { MemoryRouter } from 'react-router'
import { describe, expect, it } from 'vitest'
import type { PluginInstall, PluginReview } from '../../api/endpoints/plugins'
import { Review } from './Review'

const review = (r: Partial<PluginReview>): PluginReview => ({
    id: 'guard',
    name: 'Data Guard',
    version: '1.5.0',
    summary: 'Keeps data in.',
    adds: [],
    network: [],
    fields: [],
    limits: {},
    one_for_each_agent: false,
    hooks: [],
    programs: [],
    needs: [],
    commands: [],
    build_timeout: 600,
    scripts: [],
    blocked_by: [],
    ...r,
})
const install: PluginInstall = { id: 'i', is_update: false, source: { kind: 'git', url: 'https://github.com/harbour/data-guard' }, state: 'review', fingerprint: 'ab12', commit: '9f3c1e07b2a4ffff', started_by: 'mira', updated_at: '' }
const shown = (r: Partial<PluginReview>) =>
    renderToStaticMarkup(
        <MemoryRouter>
            <Review install={install} review={review(r)} settings={{}} onSettings={() => {}} checking={false} onCheck={() => {}} onNeeded={() => {}} />
        </MemoryRouter>
    )

describe('the review of a plugin', () => {
    it('shows what runs word for word, where it downloads, and that nothing contains it', () => {
        const html = shown({ runs: 'node a.js', commands: [['sh', './install.sh']], scripts: [{ path: 'install.sh', text: 'npm ci\ncurl x', cut: true, downloads: [1, 2] }] })
        for (const part of ['sh ./install.sh', 'npm ci', 'install.sh, line 1, 2', 'node a.js', 'everything Vizier can reach', 'The rest isn’t shown', '9f3c1e07b2a4']) expect(html).toContain(part)
    })
    it('doesn’t warn of a program where there is none', () => {
        expect(shown({})).not.toContain('everything Vizier can reach')
    })
    it('says what an update asks for that the installed version doesn’t', () => {
        const html = shown({ changes: { from: '1.4.0', more: [{ kind: 'files', name: '' }], less: [], commands: true } })
        for (const part of ['From 1.4.0 to 1.5.0', 'Read files people attach', 'New', 'Other commands run than before']) expect(html).toContain(part)
    })
    it('never links to anything but a web address', () => {
        expect(shown({ homepage: 'javascript:alert(1)' })).not.toContain('Home page')
        expect(shown({ homepage: 'https://harbour.example' })).toContain('Home page')
    })
    it('offers to review a needed plugin that isn’t there', () => {
        const need = { id: 'directory', wanted: '>=1.2', met: false, optional: false, source: { kind: 'git' as const, url: 'https://x.example/d' } }
        expect(shown({ needs: [need], blocked_by: ['plugins'] })).toContain('Review directory')
        expect(shown({ needs: [{ ...need, installed: '1.3.0', met: true }] })).not.toContain('Review directory')
    })
})

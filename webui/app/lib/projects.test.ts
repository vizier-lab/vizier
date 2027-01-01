import { describe, expect, it } from 'vitest'
import type { ChatMessage } from '../api/frames'
import {
    findSpecs,
    specFor,
    specName,
    activityOf,
    closeFile,
    isSpec,
    lastReplyAt,
    mentionToken,
    modeLabel,
    modesOf,
    openFile,
    partOf,
    projectChannel,
    projectHref,
    projectIdOf,
    sectionsOf,
    setMode,
    shownActivity,
    specOf,
    splitHeading,
    tableRows,
    unreadSince,
    withoutMention,
    worstOf,
    type ProjectSpec,
    type Review,
} from './projects'

const none: Review = { files: [], active: null }
const open = (...paths: string[]) => paths.reduce((r, p) => openFile(r, p), none)

describe('open files', () => {
    it('opens code as the file, a spec structured, and prose to read', () => {
        expect(open('src/stream.rs').files[0].mode).toBe('file')
        expect(open('specs/drops/spec.md').files[0].mode).toBe('structured')
        expect(open('README.md').files[0].mode).toBe('preview')
    })

    it('goes to a file that is open, in the mode it had unless another is asked for', () => {
        const twice = openFile(setMode(open('a.rs', 'b.rs'), 'a.rs', 'diff'), 'a.rs')
        expect(twice).toEqual({ active: 'a.rs', files: [{ path: 'a.rs', mode: 'diff' }, { path: 'b.rs', mode: 'file' }] })
        expect(openFile(twice, 'a.rs', 'file').files[0].mode).toBe('file')
    })

    it('never takes a mode the file has not', () => {
        expect(openFile(none, 'a.rs', 'structured').files[0].mode).toBe('file')
        expect(setMode(open('a.rs'), 'a.rs', 'preview').files[0].mode).toBe('file')
    })

    it('moves to the neighbour when the one on screen closes', () => {
        const three = open('a', 'b', 'c')
        expect(closeFile(three, 'c').active).toBe('b')
        expect(closeFile({ ...three, active: 'b' }, 'b').active).toBe('c')
        expect(closeFile({ ...three, active: 'a' }, 'b').active).toBe('a')
        expect(closeFile(open('a'), 'a')).toEqual(none)
        expect(closeFile(three, 'zzz')).toBe(three)
    })

    it('knows a spec by where it is', () => {
        expect(['specs/x/spec.md', 'specs/x.md', 'apps/web/specs/x/spec.md'].every(isSpec)).toBe(true)
        expect(['specs/x/plan.md', 'spec.md', 'src/specs.rs'].some(isSpec)).toBe(false)
        expect(['specs/x/plan.md', 'web/specs/x/research.md', 'specs/x/contracts/api.md', 'specs/x/notes.md', 'plan.md'].map(partOf)).toEqual(['plan', 'research', 'contract', null, null])
        expect(['specs/x/mockups/a.html', 'web/specs/x/plan.md', 'specs/x.md'].map(specOf)).toEqual(['specs/x/spec.md', 'web/specs/x/spec.md', null])
    })

    it('shows any page or prose rendered first, then as it is written', () => {
        const shown = (path: string) => modesOf(path).map((mode) => modeLabel(path, mode))
        expect(shown('site/index.html')).toEqual(['Rendered', 'HTML', 'Diff'])
        expect(shown('README.md')).toEqual(['Rendered', 'Markdown', 'Diff'])
        expect(shown('specs/x/plan.md')).toEqual(['Structured', 'Markdown', 'Diff'])
        expect(shown('a.rs')).toEqual(['File', 'Diff'])
    })

    it('reads a document by its headings and tables', () => {
        const { title, lead, sections } = sectionsOf('# T\n\nwords\n\n```\n## no\n```\n\n## D1 - Why?\n\n| A | B |\n|---|---|\n| `x` | a \\| b |\n')
        expect([title, lead, sections.length]).toEqual(['T', 'words\n\n```\n## no\n```', 1])
        expect(splitHeading(sections[0].heading)).toEqual({ id: 'D1', words: 'Why?' })
        expect(splitHeading('Setup')).toEqual({ words: 'Setup' })
        expect(tableRows(sections[0].body)).toEqual([['`x`', 'a \\| b']])
    })
})

const entry = (uid: string, timestamp: string, content: object) => ({ uid, timestamp, content }) as unknown as ChatMessage
const reply = (uid: string, at: string) => entry(uid, at, { Response: {} })

describe('unread replies', () => {
    const entries = [reply('1', '2027-01-01T10:00:00+07:00'), entry('2', '2027-01-01T10:01:00+07:00', { Request: {} }), reply('3', '2027-01-01T03:02:00Z')]

    it('are the replies since the last one seen, whatever zone the times are in', () => {
        expect(lastReplyAt(entries)).toBe('2027-01-01T03:02:00Z')
        expect(unreadSince(entries, '2027-01-01T03:02:00Z')).toBe(0)
        expect(unreadSince([...entries, reply('4', '2027-01-01T10:05:00+07:00')], '2027-01-01T03:02:00Z')).toBe(1)
        expect(unreadSince(entries, null)).toBe(2)
    })
})

describe('the activity', () => {
    const working = { id: 't1', step: 'Running the tests' }
    const finished = { id: 'r1', words: 'Done' }

    it('says what runs before what ended, and what was answered when there is nothing newer', () => {
        const answered = { id: '1', words: 'Allowed once' }
        expect(activityOf({ working: null, finished, answered })?.words).toBe('Done')
        expect(activityOf({ working: null, finished: null, answered })?.words).toBe('Allowed once')
        expect(activityOf({ working, finished })?.state).toBe('working')
        expect(activityOf({ working: null, finished })?.words).toBe('Done')
        expect(activityOf({ working: null, finished: null })).toBeNull()
    })

    it('stays away once dismissed through the steps of that turn', () => {
        const now = activityOf({ working, finished: null })!
        const next = activityOf({ working: { ...working, step: 'Reading' }, finished: null })
        expect(shownActivity(next, now.key)).toBeNull()
        expect(shownActivity(activityOf({ working: null, finished }), now.key)?.state).toBe('finished')
    })
})

describe('mentions', () => {
    it('are what is typed after an @ that starts a word', () => {
        expect(mentionToken('look at @src/st')).toEqual({ start: 8, query: 'src/st' })
        expect(mentionToken('@')).toEqual({ start: 0, query: '' })
        for (const no of ['me@here', 'look at @src ', '']) expect(mentionToken(no)).toBeNull()
        expect(withoutMention('look at @src')).toBe('look at ')
    })
})

it('names a project by its channel and its address', () => {
    expect(projectIdOf(projectChannel('p1'))).toBe('p1')
    for (const c of ['vizier-webui', 'vizier-webui-ap_1', projectChannel(''), null]) expect(projectIdOf(c)).toBeNull()
    expect(projectHref('linus', 'p1', 'a b')).toBe('/linus/projects/p1/a%20b')
})

it('says what a spec needs most', () => {
    const spec = (...statuses: string[]) => ({ requirements: statuses.map((status) => ({ status })) }) as unknown as ProjectSpec
    expect(worstOf(spec('proven', 'waiting', 'building'))).toBe('waiting')
    expect(worstOf(spec('proven', 'proven'))).toBe('proven')
    expect(worstOf(spec())).toBeUndefined()
})

describe('the name of a spec', () => {
    const specs = ['specs/012-dark-mode/spec.md', 'specs/002-dropped-clients/spec.md', 'specs/notes.md']

    it('is its number and words', () => {
        expect(specs.map(specName)).toEqual([{ number: '012', words: 'Dark mode' }, { number: '002', words: 'Dropped clients' }, { number: undefined, words: 'Notes' }])
        expect(specName('specs/20260101-dated/plan.md')).toEqual({ number: undefined, words: '20260101 dated' })
    })

    it('is found by either', () => {
        expect(findSpecs(specs, '')).toEqual(specs)
        for (const query of ['12', '012', 'mode dark', '012-dark']) expect(findSpecs(specs, query)).toEqual([specs[0]])
        expect(findSpecs(specs, '2')).toEqual([specs[1]])
        expect(findSpecs(specs, 'nothing')).toEqual([])
    })

    it('leads to the one of the branch, otherwise the newest', () => {
        expect(specFor(specs, 'feat/dropped-clients')).toBe(specs[1])
        expect(specFor(specs, '002-dropped-clients')).toBe(specs[1])
        expect(specFor(specs, 'master')).toBe(specs[0])
        expect(specFor([], 'master')).toBeNull()
    })
})

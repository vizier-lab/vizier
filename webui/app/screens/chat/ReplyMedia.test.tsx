import { renderToString } from 'react-dom/server'
import { describe, expect, it, vi } from 'vitest'
import type { VizierAttachment } from '../../api/frames'

const mode = vi.hoisted(() => ({ desktop: false }))

vi.mock('../../api/transport', async (importOriginal) => {
    const actual = await importOriginal<typeof import('../../api/transport')>()
    const at = (path: string) => {
        const relative = `${actual.API_BASE}${actual.relativeToApi(path)}`
        return mode.desktop ? `vizier-asset://localhost${relative}` : relative
    }
    return {
        ...actual,
        transport: {
            get authMode() {
                return mode.desktop ? 'desktop' : 'http'
            },
            assetUrl: at,
            saveFile: vi.fn(),
        },
    }
})

import { attachmentPath, attachmentUrl, ReplyMedia } from './ReplyMedia'

const picture: VizierAttachment = { filename: 'image.png', content: { local: '/api/v1/files/abc' } }
const remote: VizierAttachment = { filename: 'cat.png', content: { url: 'https://cdn.example/cat.png' } }

describe('where the transport fetches an attachment', () => {
    // The bug: the preview asked for /files/<last part of the URL>, so every artifact was /files/content.
    it('uses an artifact\'s own route', () => {
        const theme: VizierAttachment = { filename: 'theme.json', content: { artifact: { agent_id: 'archivist', artifact_id: 'a/1' } } }
        expect(attachmentPath(theme)).toBe('/agents/archivist/artifacts/a%2F1/content')
    })

    it('uses the path under the API for an upload', () => {
        expect(attachmentPath(picture)).toBe('/files/abc')
    })

    it('has none for a remote file or an artifact that has gone', () => {
        expect(attachmentPath(remote)).toBeNull()
        expect(attachmentPath({ filename: 'x.json', content: { artifact: { agent_id: 'a', artifact_id: 'b', available: false } } })).toBeNull()
    })
})

describe('attachments in the desktop app and the browser', () => {
    // The bug: the window fetched a bare /api/v1 path from its own origin and drew a broken image.
    it('addresses an upload through the asset scheme when desktop', () => {
        mode.desktop = true
        expect(attachmentUrl(picture)).toBe('vizier-asset://localhost/api/v1/files/abc')
    })

    it('addresses an upload through the API when in a browser', () => {
        mode.desktop = false
        expect(attachmentUrl(picture)).toBe('/api/v1/files/abc')
    })

    it('leaves a remote URL as it is, in either window', () => {
        mode.desktop = true
        expect(attachmentUrl(remote)).toBe('https://cdn.example/cat.png')
        mode.desktop = false
        expect(attachmentUrl(remote)).toBe('https://cdn.example/cat.png')
    })

    it('draws a remote picture from its own address, and waits for the small copy of ours', () => {
        mode.desktop = true
        expect(renderToString(<ReplyMedia attachments={[remote]} />)).toContain('src="https://cdn.example/cat.png"')
        const html = renderToString(<ReplyMedia attachments={[picture]} />)
        expect(html).toContain('Loading image.png')
        expect(html).not.toContain('/files/abc"')
    })
})

describe('the files of a message', () => {
    const file = (filename: string): VizierAttachment => ({ filename, content: { local: `/api/v1/files/${filename}` } })
    const html = (names: string[]) => renderToString(<ReplyMedia attachments={names.map(file)} />)

    it('shows one document as itself, with Open', () => {
        const out = html(['summary.pdf'])
        expect(out).toContain('summary.pdf')
        expect(out).toContain('>Open<')
    })

    it('offers only the download for a file nothing here can show', () => {
        const out = html(['site-export.zip'])
        expect(out).toContain('Nothing to preview')
        expect(out).not.toContain('>Open<')
    })

    it('puts several pictures in one grid, counting past four', () => {
        expect(html(['a.png', 'b.png'])).toContain('2 pictures')
        expect(html(['a.png', 'b.png', 'c.png', 'd.png', 'e.png', 'f.png'])).toContain('and 2 more')
    })

    it('bundles mixed kinds into one card with a row each', () => {
        const out = html(['summary.pdf', 'chart.png', 'walkthrough.mp4'])
        expect(out).toContain('3 files')
        expect(out).toContain('Download all')
        expect(out).toContain('walkthrough.mp4')
    })

    it('shows a person\'s files the same way', () => {
        const out = renderToString(<ReplyMedia mine attachments={[file('summary.pdf')]} />)
        expect(out).toContain('>Open<')
    })

    it('keeps the recording a message was said in as a plain player', () => {
        const voice = file('voice.ogg')
        const out = renderToString(<ReplyMedia mine attachments={[voice, file('summary.pdf')]} spoken={{ attachment: voice, transcript: 'Read this' }} />)
        expect(out).not.toContain('voice.ogg<')
        expect(out).toContain('>Open<')
    })
})

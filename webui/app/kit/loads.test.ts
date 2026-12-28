import { describe, expect, it } from 'vitest'
import { blockedLoads, failedLoad, folderWorker, frameFolder } from './loads'

// Stand-ins for the elements: the tests run without a DOM.
const element = (tagName: string, fields: Record<string, string>) => ({ tagName, ...fields }) as unknown as EventTarget

describe('failed loads', () => {
    it('names the address of an element that failed to load', () => {
        const script = element('SCRIPT', { src: 'http://vizier-app.localhost/t/src/main.js' })
        expect(failedLoad(script)).toBe('http://vizier-app.localhost/t/src/main.js')
        const link = element('LINK', { href: 'http://vizier-app.localhost/t/app.css' })
        expect(failedLoad(link)).toBe('http://vizier-app.localhost/t/app.css')
        const video = element('VIDEO', { src: '', currentSrc: 'http://vizier-app.localhost/t/a.webm' })
        expect(failedLoad(video)).toBe('http://vizier-app.localhost/t/a.webm')
    })

    it('ignores what is not an element with an address', () => {
        expect(failedLoad(null)).toBeNull()
        expect(failedLoad({} as EventTarget)).toBeNull()
        expect(failedLoad(element('DIV', {}))).toBeNull()
    })
})

describe('blocked loads', () => {
    it('knows the failed load of a file the policy blocked, whatever its fragment', () => {
        const blocked = blockedLoads()
        blocked.add('https://elsewhere.test/a.js')
        expect(blocked.has('https://elsewhere.test/a.js#x')).toBe(true)
        expect(blocked.has('https://elsewhere.test/b.js')).toBe(false)
    })
})

describe('the frame folder', () => {
    it('is the document address when it ends in a slash', () => {
        expect(frameFolder('http://vizier-app.localhost/t1/?x=1#y')).toBe('http://vizier-app.localhost/t1/')
        expect(frameFolder('http://h/api/v1/ui-frames/t1')).toBeNull()
        expect(frameFolder('about:srcdoc')).toBeNull()
    })
})

describe('workers from the frame folder', () => {
    class Native {
        url: string
        options?: WorkerOptions
        constructor(url: string | URL, options?: WorkerOptions) {
            this.url = String(url)
            this.options = options
        }
    }
    const blobs: string[] = []
    const Shim = folderWorker(Native as unknown as typeof Worker, 'http://vizier-app.localhost/t1/', (source) => {
        blobs.push(source)
        return `blob:${blobs.length}`
    })

    it('starts a file of the folder as a blob that imports it', () => {
        const worker = new Shim('physics.js') as unknown as Native
        expect(worker.url).toBe('blob:1')
        expect(blobs[0]).toBe('importScripts("http://vizier-app.localhost/t1/physics.js");')
    })

    it('leaves other addresses and module workers to the browser', () => {
        expect((new Shim('blob:abc') as unknown as Native).url).toBe('blob:abc')
        expect((new Shim('https://elsewhere.test/w.js') as unknown as Native).url).toBe('https://elsewhere.test/w.js')
        const module = new Shim('mod.js', { type: 'module' }) as unknown as Native
        expect(module.url).toBe('mod.js')
        expect(blobs).toHaveLength(1)
    })
})

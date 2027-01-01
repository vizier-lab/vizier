import { useEffect, useRef, useState, type CSSProperties } from 'react'
import { projectHost } from '../../../stores/projects'
import { useWorkspace } from '../workspace'
import { Unreadable, useFile } from './documents'

/** Many pages set no background and count on a browser's white one, whatever the theme here. */
const PAPER: CSSProperties = { background: 'Canvas', colorScheme: 'light', border: 0 }

/** The address of an HTML file in a frame. It changes with `version`, which loads the page again. */
function useFrame(path: string, version: string) {
    const { scope } = useWorkspace()
    const [frame, setFrame] = useState<{ path: string; src?: string; error?: string } | null>(null)
    useEffect(() => {
        if (!version) return
        let alive = true
        projectHost()
            .then((host) => host.frame(scope, path))
            .then(
                (src) => alive && setFrame({ path, src: src.startsWith('data:') ? src : `${src}?v=${version}` }),
                (e: unknown) => alive && setFrame({ path, error: e instanceof Error ? e.message : 'The page did not load.' })
            )
        return () => {
            alive = false
        }
    }, [scope, path, version])
    return frame?.path === path ? frame : null
}

/** A page of the project as it is meant to look. It loads what is in the project, and nothing from outside it. */
export function HtmlDocument({ path, onReady }: { path: string; onReady: () => void }) {
    const { value: file, error } = useFile(path, onReady)
    const frame = useFrame(path, file?.sha256 ?? '')
    const page = useRef<HTMLIFrameElement>(null)
    const foot = useRef<HTMLDivElement>(null)
    // The page reaches under the message box, and is told how much of it that hides.
    const makeRoom = () => page.current?.contentWindow?.postMessage({ vizierRoom: foot.current?.offsetHeight ?? 0 }, '*')
    const src = frame?.src
    useEffect(() => {
        if (!foot.current) return
        const watch = new ResizeObserver(makeRoom)
        watch.observe(foot.current)
        return () => watch.disconnect()
    }, [src])
    if (error || file?.text === null || frame?.error) return <Unreadable path={path} message={error ?? frame?.error ?? file?.note ?? 'It isn’t text.'} />
    if (!src) return null
    return (
        <>
            <iframe ref={page} key={src} title={path} src={src} onLoad={makeRoom} sandbox="allow-scripts" referrerPolicy="no-referrer" className="min-h-0 w-full flex-1" style={PAPER} />
            <div ref={foot} aria-hidden className="invisible absolute bottom-0 h-(--surface-bottom) w-0" />
        </>
    )
}

/** How wide a page is drawn before it is made small. */
const DRAWN = 960

/** A page in small, to know it by. */
export function HtmlThumbnail({ path, version, width, height }: { path: string; version: string; width: number; height: number }) {
    const src = useFrame(path, version)?.src
    const scale = width / DRAWN
    if (!src) return null
    return <iframe key={src} title={path} src={src} sandbox="allow-scripts" referrerPolicy="no-referrer" loading="lazy" tabIndex={-1} style={{ ...PAPER, width: DRAWN, height: height / scale, transform: `scale(${scale})`, transformOrigin: '0 0' }} />
}

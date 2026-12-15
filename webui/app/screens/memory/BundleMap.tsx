import { MemoryGraph, SearchField, Skeleton, TextLink } from '@vizier/design'
import { useEffect, useMemo, useState } from 'react'
import { useNavigate } from 'react-router'
import { bundlesGraph, type Bundle, type GraphDto } from '../../api/endpoints/memory'
import { count } from '../../lib/format'
import { bundleMap, ON_MAP } from '../../lib/memoryGraph'
import { bundleHref } from '../../lib/memoryTree'
import { useMobile } from '../../lib/useMobile'

/** Bundles as dots, larger the more they hold, joined where their documents link to each other. */
export function BundleMap({ agentId, bundles }: { agentId: string; bundles: Bundle[] }) {
    const navigate = useNavigate()
    const mobile = useMobile()
    const [graph, setGraph] = useState<GraphDto | null>(null)
    const [find, setFind] = useState('')
    useEffect(() => {
        let live = true
        // Without its links the map still shows the bundles.
        bundlesGraph(agentId).then(
            (g) => live && setGraph(g),
            () => live && setGraph({ nodes: [], edges: [] })
        )
        return () => {
            live = false
        }
    }, [agentId])

    const map = useMemo(() => graph && bundleMap(bundles, graph, mobile ? 4 : 10), [bundles, graph, mobile])
    if (!map) return <Skeleton className="m-24 flex-1" />

    const q = find.trim().toLowerCase()
    const found = q ? map.nodes.find((n) => n.label.toLowerCase().includes(q)) : undefined
    const open = (name: string) => navigate(bundleHref(agentId, name))
    return (
        <>
            <MemoryGraph
                className="min-h-0 flex-1 rounded-none"
                nodes={map.nodes}
                edges={map.edges}
                selectedId={found?.id}
                onSelect={(id) => id && open(id)}
                onOpen={open}
                controls={
                    <form
                        className="w-180"
                        onSubmit={(e) => {
                            e.preventDefault()
                            if (found) open(found.id)
                        }}
                    >
                        <SearchField aria-label="Find a bundle" placeholder="Find a bundle" value={find} onValueChange={setFind} />
                    </form>
                }
            />
            <p className="flex min-h-48 shrink-0 flex-wrap items-center justify-center gap-x-8 px-16 py-8 type-small text-faint">
                <span role="status">
                    {q && !found ? 'No bundle on the map has that name.' : bundles.length > ON_MAP ? `The ${ON_MAP} largest of ${count(bundles.length)} bundles.` : 'A larger dot holds more documents. Pick one to open it.'}
                </span>
                {bundles.length > ON_MAP && <TextLink onClick={() => navigate(`/${agentId}/memory?all=bundles`)}>Show all</TextLink>}
            </p>
        </>
    )
}

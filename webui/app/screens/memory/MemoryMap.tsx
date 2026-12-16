import { MemoryGraph, SearchField, Skeleton, TextLink, type GraphEdge, type GraphNode } from '@vizier/design'
import { useEffect, useMemo, useState } from 'react'
import { useNavigate } from 'react-router'
import { bundleGraph, bundlesGraph, type Bundle, type GraphDto } from '../../api/endpoints/memory'
import { count } from '../../lib/format'
import { bundleMap, DOCS_ON_MAP, documentMap, ON_MAP } from '../../lib/memoryGraph'
import { bundleHref, bundleMapHref, docFrom } from '../../lib/memoryTree'
import { useMobile } from '../../lib/useMobile'
import { PageEmpty } from '../shared/Entries'

/** How many dots carry their name all the time. */
const useNamed = () => (useMobile() ? 4 : 10)

/** Bundles as dots, larger the more they hold, joined where their documents link to each other. One opens as a map of its own. */
export function BundleMap({ agentId, bundles }: { agentId: string; bundles: Bundle[] }) {
    const navigate = useNavigate()
    const named = useNamed()
    const [graph, setGraph] = useState<GraphDto | null>(null)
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

    const map = useMemo(() => graph && bundleMap(bundles, graph, named), [bundles, graph, named])
    if (!map) return <Skeleton className="m-24 flex-1" />
    const more = bundles.length > ON_MAP
    return (
        <MemoryMap
            {...map}
            what="bundle"
            note={more ? `The ${ON_MAP} largest of ${count(bundles.length)} bundles.` : 'A larger dot holds more documents. Pick one to open it.'}
            all={more ? `/${agentId}/memory?all=bundles` : undefined}
            onOpen={(name) => navigate(bundleMapHref(agentId, name))}
        />
    )
}

/** One bundle's documents as dots, larger the more they are linked, joined where one links to another. */
export function DocumentMap({ agentId, bundle }: { agentId: string; bundle: string }) {
    const navigate = useNavigate()
    const named = useNamed()
    const [graph, setGraph] = useState<GraphDto | null>(null)
    const [error, setError] = useState<string>()
    useEffect(() => {
        let live = true
        setGraph(null)
        setError(undefined)
        bundleGraph(agentId, bundle).then(
            (g) => live && setGraph(g),
            (e) => live && setError(e instanceof Error ? e.message : 'Try again in a moment.')
        )
        return () => {
            live = false
        }
    }, [agentId, bundle])

    const map = useMemo(() => graph && documentMap(graph, named), [graph, named])
    if (error) return <PageEmpty kind="error" title="Couldn’t load this map" message={error} />
    if (!map) return <Skeleton className="m-24 flex-1" />
    if (map.total === 0) return <PageEmpty kind="empty" icon="memory" title="No documents in this bundle" message="It may have been deleted." />
    const more = map.total > DOCS_ON_MAP
    return (
        <MemoryMap
            nodes={map.nodes}
            edges={map.edges}
            what="document"
            note={
                more
                    ? `The ${DOCS_ON_MAP} most linked of ${count(map.total)} documents.`
                    : map.edges.length > 0
                      ? 'A larger dot has more links. Pick one to open it.'
                      : 'These documents don’t link to each other yet. Pick one to open it.'
            }
            all={more ? bundleHref(agentId, bundle) : undefined}
            onOpen={(path) => navigate(docFrom(agentId, bundle, path, bundleMapHref(agentId, bundle)))}
        />
    )
}

type MapProps = {
    nodes: GraphNode[]
    edges: GraphEdge[]
    what: 'bundle' | 'document'
    note: string
    /** Where the rest are listed, when the map leaves some out. */
    all?: string
    onOpen: (id: string) => void
}

function MemoryMap({ nodes, edges, what, note, all, onOpen }: MapProps) {
    const navigate = useNavigate()
    const [find, setFind] = useState('')
    const q = find.trim().toLowerCase()
    const found = q ? nodes.find((n) => n.label.toLowerCase().includes(q)) : undefined
    return (
        <>
            <MemoryGraph
                className="min-h-0 flex-1 rounded-none"
                nodes={nodes}
                edges={edges}
                selectedId={found?.id}
                onSelect={(id) => id && onOpen(id)}
                // Enter on a dot.
                onOpen={onOpen}
                controls={
                    <form
                        className="w-180"
                        onSubmit={(e) => {
                            e.preventDefault()
                            if (found) onOpen(found.id)
                        }}
                    >
                        <SearchField aria-label={`Find a ${what}`} placeholder={`Find a ${what}`} value={find} onValueChange={setFind} />
                    </form>
                }
            />
            <p className="flex min-h-48 shrink-0 flex-wrap items-center justify-center gap-x-8 px-16 py-8 type-small text-faint">
                <span role="status">{q && !found ? `No ${what} on the map has that name.` : note}</span>
                {all && <TextLink onClick={() => navigate(all)}>Show all</TextLink>}
            </p>
        </>
    )
}

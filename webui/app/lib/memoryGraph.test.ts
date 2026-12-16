import { expect, it } from 'vitest'
import { bundleMap, bySize, DOCS_ON_MAP, documentMap, ON_MAP } from './memoryGraph'

const bundle = (name: string, concept_count: number) => ({ name, concept_count, updated_at: null, link_count: 0 })
const edge = (source: string, target: string, broken = false) => ({ source, target, broken })

it('puts the largest bundles first, and equal ones by name', () => {
    expect(bySize([bundle('b', 2), bundle('c', 9), bundle('a', 2)]).map((b) => b.name)).toEqual(['c', 'a', 'b'])
})

it('draws the largest bundles, names the first few and keeps only links between what is drawn', () => {
    const many = Array.from({ length: ON_MAP + 5 }, (_, i) => bundle(`b${i}`, 100 - i))
    const last = `b${ON_MAP + 4}`
    const map = bundleMap(many, { nodes: [], edges: [edge('b0', 'b1'), edge('b0', last), edge('b1', 'b2', true)] }, 3)
    expect(map.nodes).toHaveLength(ON_MAP)
    expect(map.nodes.filter((n) => !n.quiet).map((n) => n.id)).toEqual(['b0', 'b1', 'b2'])
    expect(map.edges).toEqual([{ from: 'b0', to: 'b1' }])
})

it('gives an empty bundle a size', () => {
    expect(bundleMap([bundle('new', 0)], { nodes: [], edges: [] }, 1).nodes[0].weight).toBe(1)
})

const doc = (slug: string, boundary = false) => ({ slug, bundle: boundary ? slug : 'b', title: slug.toUpperCase(), tags: [], boundary })

it('draws a bundle’s documents by how linked they are, without other bundles or broken links', () => {
    const map = documentMap({ nodes: [doc('a'), doc('b'), doc('c'), doc('work', true)], edges: [edge('a', 'c'), edge('b', 'c'), edge('a', 'gone', true), edge('b', 'work')] }, 1)
    expect(map.nodes.map((n) => [n.id, n.label, n.weight, n.quiet])).toEqual([
        ['c', 'C', 3, false],
        ['a', 'A', 2, true],
        ['b', 'B', 2, true],
    ])
    expect(map.edges).toEqual([
        { from: 'a', to: 'c' },
        { from: 'b', to: 'c' },
    ])
    expect(map.total).toBe(3)
})

it('keeps to the most linked documents of a big bundle', () => {
    const map = documentMap({ nodes: Array.from({ length: DOCS_ON_MAP + 20 }, (_, i) => doc(`d${i}`)), edges: [edge('d99', 'd98')] }, 4)
    expect(map.nodes).toHaveLength(DOCS_ON_MAP)
    expect(map.nodes.slice(0, 2).map((n) => n.id)).toEqual(['d98', 'd99'])
    expect(map.total).toBe(DOCS_ON_MAP + 20)
})

import { expect, it } from 'vitest'
import { bundleMap, bySize, ON_MAP } from './memoryGraph'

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

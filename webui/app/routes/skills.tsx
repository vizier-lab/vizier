import { Button, EntryList, EntryRow, Skeleton } from '@vizier/design'
import { useEffect, useState } from 'react'
import { useParams } from 'react-router'
import { paged, type Page } from '../api/client'
import type { Skill } from '../api/endpoints/skills'
import { useAgentAllows } from '../lib/access'
import { usePagedList } from '../lib/usePagedList'
import { FindBar, NothingMatched, PageEmpty, Pager, Section, Sections, needsSearch, useGo } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'

/** How many of a scope show before "Show all", and how many are read to tell whether to cut. */
const FIRST = 10
const READ = FIRST + 2

const SCOPES = [
    { scope: 'agent', title: 'This agent' },
    { scope: 'global', title: 'Every agent' },
] as const

/** The skills the agent can use: its own, and those every agent has. A skill opens on its own page. */
export default function Skills() {
    const { agentId = '' } = useParams()
    return <SkillList key={agentId} agentId={agentId} />
}

function SkillList({ agentId }: { agentId: string }) {
    const go = useGo()
    const writes = useAgentAllows(agentId, 'write_memory')
    const path = `/agents/${agentId}/skills?scope=all`
    const list = usePagedList<Skill>(path, { sort: 'name' })
    const [first, setFirst] = useState<Page<Skill>[] | null>(null)
    const [error, setError] = useState<Error | null>(null)
    useEffect(() => {
        const ctl = new AbortController()
        Promise.all(SCOPES.map((s) => paged<Skill>(path, { filter: s.scope, sort: 'name', limit: READ }, ctl.signal))).then(setFirst, (e) => e?.name !== 'AbortError' && setError(e))
        return () => ctl.abort()
    }, [path])

    const create = go(`/${agentId}/skills/new/edit?scope=agent`).onSelect
    const add = writes && (
        <Button variant="primary" icon="plus" onClick={create}>
            New skill
        </Button>
    )
    const row = (s: Skill) => <EntryRow key={`${s.scope}:${s.name}`} mono name={`/${s.name}`} detail={s.description} {...go(`/${agentId}/skills/${encodeURIComponent(s.name)}?scope=${s.scope}`)} />

    const scope = SCOPES.find((s) => s.scope === list.state.filter)
    const total = first?.reduce((n, p) => n + p.total, 0) ?? 0
    const listing = !!scope || list.state.q !== '' || list.search !== ''
    const failed = error ?? (listing ? list.error : null)
    const find = <FindBar label="Search skills" value={list.search} onValueChange={list.setSearch} />

    return (
        <PageFrame
            title={scope ? `Skills of ${scope.title.toLowerCase()}` : 'Skills'}
            back={scope ? { href: `/${agentId}/skills`, label: 'Skills' } : undefined}
            width="column"
            actions={!scope && total > 0 && add}
        >
            {failed ? (
                <PageEmpty kind="error" title="Couldn’t load the skills" message={failed.message} />
            ) : !first ? (
                <Skeleton variant="sections" />
            ) : total === 0 ? (
                <PageEmpty kind="empty" icon="skills" title="No skills yet" message="A skill is a reusable behaviour the agent, or you, can invoke by name." action={add} />
            ) : listing ? (
                <>
                    {find}
                    {!list.data ? (
                        <Skeleton variant="rows" />
                    ) : list.data.items.length === 0 ? (
                        <NothingMatched />
                    ) : (
                        <EntryList aria-label="Skills" className="mt-0">
                            {list.data.items.map(row)}
                        </EntryList>
                    )}
                    <Pager page={list.state.page} total={list.data?.total ?? 0} onPage={list.setPage} />
                </>
            ) : (
                <>
                    {needsSearch(total) && find}
                    <Sections>
                        {SCOPES.map(({ scope, title }, i) => {
                            const { items, total } = first[i]
                            const cut = total > READ
                            return (
                                total > 0 && (
                                    <Section key={scope} title={title}>
                                        <EntryList aria-label={title} showAll={cut ? { total, ...go(`/${agentId}/skills?filter=${scope}`) } : undefined}>
                                            {(cut ? items.slice(0, FIRST) : items).map(row)}
                                        </EntryList>
                                    </Section>
                                )
                            )
                        })}
                    </Sections>
                </>
            )}
        </PageFrame>
    )
}

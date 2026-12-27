import { Button, CodeBlock, EntryRow, FileTypeTag, KeyValueList, SettingsFold, Skeleton } from '@vizier/design'
import { useEffect, useState } from 'react'
import { useNavigate, useParams, useSearchParams } from 'react-router'
import { ApiError } from '../api/client'
import { deleteSkill, getSkill, type Skill } from '../api/endpoints/skills'
import { relativeTime } from '../lib/format'
import { useReturnTo } from '../lib/returnTo'
import { ConfirmDialog } from '../screens/shared/ConfirmDialog'
import { DeleteSection, Group, PageEmpty, Section, Sections } from '../screens/shared/Entries'
import { Markdown } from '../screens/shared/Markdown'
import { PageFrame } from '../screens/shared/PageFrame'
import { toast } from '../stores/toasts'
import { useAgentAllows } from '../lib/access'

/** One skill: its SKILL.md as it reads, then its files and details. */
export default function SkillPage() {
    const { agentId = '', slug = '' } = useParams()
    const writes = useAgentAllows(agentId, 'write_memory')
    const [params] = useSearchParams()
    const navigate = useNavigate()
    const up = useReturnTo(`/${agentId}/skills`)
    const scope = params.get('scope') === 'global' ? 'global' : 'agent'
    const [skill, setSkill] = useState<Skill | null>(null)
    const [missing, setMissing] = useState(false)
    const [deleting, setDeleting] = useState(false)

    // No scope named (a `[[skill:slug]]` link, which cannot know it): the agent's skill wins,
    // as it does when the agent invokes one, and a global skill of that name is the fallback.
    const scopeNamed = params.has('scope')
    useEffect(() => {
        const notFound = (e: unknown) => e instanceof ApiError && e.status === 404
        const fail = (e: unknown) => {
            if (notFound(e)) setMissing(true)
            else toast.error("Couldn't load the skill", e instanceof Error ? e.message : undefined)
        }
        getSkill(scope, agentId, slug).then(setSkill, (e) => {
            if (!notFound(e) || scopeNamed) return fail(e)
            getSkill('global', agentId, slug).then(() => navigate(`?scope=global`, { replace: true }), fail)
        })
    }, [agentId, slug, scope, scopeNamed, navigate])

    const remove = async () => {
        try {
            await deleteSkill(scope, agentId, slug)
            toast.success('Skill deleted')
            navigate(`/${agentId}/skills`)
        } catch (e) {
            setDeleting(false)
            toast.error("Couldn't delete the skill", e instanceof Error ? e.message : undefined)
        }
    }

    const back = { href: up, label: 'Skills' }
    if (missing) {
        return (
            <PageFrame title={`/${slug}`} back={back} width="column">
                <PageEmpty kind="error" title="This skill isn’t there" message="It may have been deleted, or it belongs to another scope. Every skill is listed on Skills." />
            </PageFrame>
        )
    }

    return (
        <PageFrame
            width="column"
            back={back}
            title={`/${slug}`}
            actions={
                writes && (
                    <Button icon="pencil" disabled={!skill} onClick={() => navigate(`/${agentId}/skills/${encodeURIComponent(slug)}/edit?scope=${scope}`)}>
                        Edit
                    </Button>
                )
            }
        >
            {!skill ? (
                <Skeleton variant="prose" />
            ) : (
                <>
                    <article className="max-w-[72ch]">
                        <Markdown size="document">{skill.content}</Markdown>
                    </article>
                    <div className="mt-32">
                        <Sections>
                            {skill.resources.length > 0 && (
                                <Section title="Files">
                                    <Group label="Files" items={skill.resources} render={(r) => <EntryRow key={r} mono lead={<FileTypeTag file={r} />} name={r} />} />
                                </Section>
                            )}
                            <Section title="Details">
                                <div className="-my-8 flex flex-col">
                                    <SettingsFold label="When it is used" summary={`Version ${skill.version}`}>
                                        <p className="type-ui-para text-muted">{skill.description}</p>
                                        <KeyValueList
                                            items={[
                                                { label: 'Invoke', value: <span className="type-mono-sm">/{skill.name} [input]</span> },
                                                ...(skill.keywords.length > 0 ? [{ label: 'Keywords', value: skill.keywords.join(', ') }] : []),
                                                { label: 'Used by', value: scope === 'agent' ? 'This agent' : 'Every agent' },
                                                ...(skill.updated ? [{ label: 'Updated', value: relativeTime(skill.updated) }] : []),
                                            ]}
                                        />
                                    </SettingsFold>
                                    <SettingsFold label="Source" summary="SKILL.md">
                                        <CodeBlock code={skill.content} language="markdown" filename="SKILL.md" />
                                    </SettingsFold>
                                </div>
                            </Section>
                            {writes && <DeleteSection what="Its files go with it." onClick={() => setDeleting(true)}>Delete skill</DeleteSection>}
                        </Sections>
                    </div>
                </>
            )}

            <ConfirmDialog
                open={deleting}
                title={`Delete /${slug}?`}
                removes={['The skill and its resources']}
                confirmLabel="Delete skill"
                onConfirm={() => void remove()}
                onCancel={() => setDeleting(false)}
            />
        </PageFrame>
    )
}

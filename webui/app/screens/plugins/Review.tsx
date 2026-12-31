import { Button, CodeBlock, KeyValueList, Notice, PluginFact, PluginFacts, PluginHead, SettingsFold } from '@vizier/design'
import type { PluginInstall, PluginReview } from '../../api/endpoints/plugins'
import { asksFor, blockerText, bringsWith, sourceText, versions } from '../../lib/plugins'
import { AddonField } from '../integrations/AddonForm'
import { Section, Sections } from '../shared/Entries'
import { Markdown } from '../shared/Markdown'
import { aboutOf, Facts, Programs } from './shared'

type Props = {
    install: PluginInstall
    review: PluginReview
    settings: Record<string, unknown>
    onSettings: (next: Record<string, unknown>) => void
    checking: boolean
    onCheck: () => void
    onNeeded: (id: string) => void
}

/** Everything there is to know of a package before a person approves it: its reach first, then what runs, word for word. */
export function Review({ install, review, settings, onSettings, checking, onCheck, onNeeded }: Props) {
    const blocked = blockerText(review)
    const asks = asksFor(review)
    const brings = bringsWith(review.adds)
    const runs = !!review.runs || review.commands.length > 0
    const downloads = review.scripts.filter((s) => s.downloads.length > 0)
    return (
        <>
            {blocked && (
                <Notice
                    tone="failed"
                    title={blocked.title}
                    className="mb-24"
                    actions={
                        blocked.again && (
                            <Button size="sm" icon="refresh" loading={checking} onClick={onCheck}>
                                Check again
                            </Button>
                        )
                    }
                >
                    {blocked.detail}
                </Notice>
            )}
            <PluginHead name={review.name} version={review.version} summary={review.summary} meta={aboutOf(review)} />
            <Sections>
                {review.changes && <Differences review={review} />}
                <Section title="What it asks for">
                    {asks.length > 0 ? <Facts facts={asks} label="What it asks for" /> : <p className="type-ui-para text-muted">Nothing but its own tools’ input.</p>}
                    {runs && (
                        <Notice tone="retrying" icon="alert" title="It runs with everything Vizier can reach on this server.">
                            What it asks for limits what Vizier gives it, not what its program can do. Install it only if you trust its author.
                        </Notice>
                    )}
                    {runs && !review.one_for_each_agent && <p className="type-small-para text-muted">One copy serves all agents, so it receives the settings and secrets of each agent that uses it.</p>}
                </Section>
                {brings.length > 0 && (
                    <Section title="What it adds">
                        <Facts facts={brings} label="What it adds" />
                    </Section>
                )}
                {review.needs.length > 0 && (
                    <Section title="Other plugins" description="Each is reviewed and approved by itself.">
                        <PluginFacts aria-label="Other plugins it needs">
                            {review.needs.map((n) => (
                                <PluginFact
                                    key={n.id}
                                    state={n.met ? 'met' : n.optional ? 'unknown' : 'missing'}
                                    name={n.name ?? n.id}
                                    detail={[n.optional && 'Optional', n.why, n.wanted !== '*' && `Version ${versions(n.wanted)}`].filter(Boolean).join('. ')}
                                    fact={n.installed ? `${n.installed} installed` : 'Not installed'}
                                    tone={n.met || n.optional ? undefined : 'failed'}
                                    action={
                                        !n.met && n.source ? (
                                            <Button size="sm" aria-label={`Review ${n.name ?? n.id}`} onClick={() => onNeeded(n.id)}>
                                                Review
                                            </Button>
                                        ) : undefined
                                    }
                                />
                            ))}
                        </PluginFacts>
                    </Section>
                )}
                {review.programs.length > 0 && (
                    <Section title="What it needs" description="On the server. Vizier doesn’t install these.">
                        <Programs programs={review.programs} />
                    </Section>
                )}
                {review.fields.length > 0 && (
                    <Section title="Settings" description="For the whole install. You can change them later.">
                        <div className="flex flex-col gap-16">
                            {review.fields.map((f) => (
                                <AddonField key={f.key} field={f} locked={false} stored={undefined} value={settings[f.key]} onChange={(value) => onSettings({ ...settings, [f.key]: value })} />
                            ))}
                        </div>
                    </Section>
                )}
                {runs && (
                    <Section title="What will run" description={review.commands.length > 0 ? `To build it, with up to ${minutes(review.build_timeout)}, and then to run it.` : 'Nothing has to be built.'}>
                        {review.commands.length > 0 && <CodeBlock language="to build it" code={review.commands.map((c) => c.join(' ')).join('\n')} />}
                        {review.scripts.map((s) => (
                            <CodeBlock key={s.path} filename={s.path} lineNumbers code={s.text} note={s.cut ? 'It is longer than this. The rest isn’t shown.' : undefined} />
                        ))}
                        {downloads.length > 0 && (
                            <Notice tone="retrying" icon="download" title="It downloads something.">
                                {downloads.map((s) => `${s.path}, line ${s.downloads.join(', ')}`).join('; ')}. Vizier can’t tell you what is in it, or whether it changes later.
                            </Notice>
                        )}
                        {review.runs && <CodeBlock language="to run it" code={review.runs} />}
                    </Section>
                )}
                <Section title="Exact version">
                    <KeyValueList
                        items={[
                            { label: 'From', value: <span className="type-code">{sourceText(install.source)}</span> },
                            ...(install.commit ? [{ label: 'Commit', value: <span className="type-code">{install.commit.slice(0, 12)}</span> }] : []),
                            { label: 'Fingerprint', value: <span className="type-code">{install.fingerprint?.slice(0, 24)}…</span> },
                        ]}
                    />
                </Section>
                {review.description && (
                    <SettingsFold label="Its description">
                        <Markdown>{review.description}</Markdown>
                    </SettingsFold>
                )}
            </Sections>
        </>
    )
}

const minutes = (seconds: number) => (seconds < 120 ? `${seconds} seconds` : `${Math.round(seconds / 60)} minutes`)

/** What an update changes, new permissions first. */
export function Differences({ review }: { review: PluginReview }) {
    const { changes } = review
    if (!changes) return null
    const none: Pick<PluginReview, 'hooks'> = { hooks: [] }
    const say = (adds: typeof changes.more) => [...asksFor({ adds, ...none }), ...bringsWith(adds, false), ...other(adds)]
    const more = say(changes.more)
    const less = say(changes.less)
    return (
        <Section title="What changes" description={`From ${changes.from} to ${review.version}. ${changes.from} keeps running until this one works.`}>
            {more.length + less.length === 0 && !changes.commands && <p className="type-ui-para text-muted">It asks for nothing new and adds nothing new.</p>}
            {more.length + less.length > 0 && (
                <PluginFacts aria-label="What changes">
                    {more.map((f) => (
                        <PluginFact key={`+${f.name}`} icon="plus" name={f.name} detail={f.detail} fact="New" tone="waiting" />
                    ))}
                    {less.map((f) => (
                        <PluginFact key={`-${f.name}`} icon="minimize" name={f.name} detail={f.detail} fact="Gone" />
                    ))}
                </PluginFacts>
            )}
            {changes.commands && (
                <Notice tone="retrying" icon="alert" title="Other commands run than before.">
                    They are shown under “What will run”.
                </Notice>
            )}
        </Section>
    )
}

const other = (adds: { kind: string; name: string }[]) =>
    adds.flatMap(({ kind, name }) =>
        kind === 'program' ? [{ name, detail: 'A program it needs' }] : kind === 'plugin' ? [{ name, detail: 'A plugin it needs' }] : kind === 'setting' ? [{ name, detail: 'A setting' }] : []
    )

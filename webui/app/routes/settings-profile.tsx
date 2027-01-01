import { Avatar, Button, Icon, Notice, PersonPortrait, Skeleton, Textarea, TextField } from '@vizier/design'
import { useEffect, useState } from 'react'
import { useSearchParams } from 'react-router'
import { myProfile, type Profile, type ProfileChange } from '../api/endpoints/auth'
import { assetSrc } from '../lib/fileUrls'
import { changeMyProfile } from '../lib/myProfile'
import { ConnectedAccounts } from '../screens/settings/ConnectedAccounts'
import { MyAvatar } from '../screens/settings/MyAvatar'
import { PasswordSection } from '../screens/settings/PasswordSection'
import { FormBar, Section, Sections } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { useSession } from '../stores/session'
import { toast } from '../stores/toasts'

const LIMITS = { name: 60, bio: 120, notes: 2000 }

type Draft = { name: string; aliases: string; bio: string; notes: string }
const FIELDS = ['name', 'aliases', 'bio', 'notes'] as const

const draftOf = (p: Profile, username: string): Draft => ({ name: p.display_name || username, aliases: p.alias.join(', '), bio: p.bio ?? '', notes: p.notes ?? '' })

/** Only what was edited is sent, so a change made on another device meanwhile is kept. */
export function changesOf(saved: Draft, now: Draft, username: string): ProfileChange {
    const change: ProfileChange = {}
    const name = now.name.trim()
    if (now.name !== saved.name) change.display_name = name === username ? '' : name
    if (now.aliases !== saved.aliases)
        change.alias = now.aliases
            .split(',')
            .map((a) => a.trim())
            .filter(Boolean)
    if (now.bio !== saved.bio) change.bio = now.bio
    if (now.notes !== saved.notes) change.notes = now.notes
    return change
}

export default function SettingsProfile() {
    const user = useSession((s) => s.user)
    const [saved, setSaved] = useState<Draft>()
    const [draft, setDraft] = useState<Partial<Draft>>({})
    const [busy, setBusy] = useState(false)
    const [problem, setProblem] = useState<string>()
    const [params, setParams] = useSearchParams()
    const editAvatar = (open: boolean) => setParams(open ? { avatar: '' } : {}, { replace: true })
    const username = user?.username ?? ''

    useEffect(() => {
        myProfile().then(
            (p) => setSaved(draftOf(p, username)),
            (e) => setProblem(e instanceof Error ? e.message : 'Your profile could not be loaded.')
        )
    }, [username])

    if (!user) return null
    const now = saved && { ...saved, ...draft }
    const dirty = !!now && FIELDS.some((f) => now[f] !== saved[f])
    const over = !!now && ([...now.bio].length > LIMITS.bio || [...now.notes].length > LIMITS.notes)
    const put = (field: keyof Draft) => (e: { target: { value: string } }) => setDraft((d) => ({ ...d, [field]: e.target.value }))
    const name = now?.name.trim() || user.name || username
    const face = { userId: user.user_id, look: user.look }

    const save = async () => {
        if (!now || !saved) return
        setBusy(true)
        try {
            setSaved(draftOf(await changeMyProfile(changesOf(saved, now, username)), username))
            setDraft({})
            toast.success('Profile saved')
        } catch (e) {
            toast.error('Couldn’t save your profile', e instanceof Error ? e.message : undefined)
        } finally {
            setBusy(false)
        }
    }

    return (
        <PageFrame title="Profile" width="gallery">
            <div className="@container/profile">
                <div className="flex items-start gap-32">
                    <div className="min-w-0 flex-1">
                        <Sections>
                            <Section title="You">
                                {problem ? (
                                    <Notice tone="failed">{problem}</Notice>
                                ) : !now ? (
                                    <Skeleton className="h-280" />
                                ) : (
                                    <>
                                        <div className="flex items-start gap-20">
                                            <button
                                                type="button"
                                                data-no-portrait
                                                aria-label="Change your avatar"
                                                title="Change your avatar"
                                                onClick={() => editAvatar(true)}
                                                className="group relative mt-4 flex shrink-0 rounded-2xl @min-[890px]/profile:hidden focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-live"
                                            >
                                                <Avatar {...face} name={name} src={assetSrc(user.photo)} size="xl" square />
                                                <span
                                                    aria-hidden
                                                    className="absolute -right-4 -bottom-4 inline-flex size-22 items-center justify-center rounded-full border border-border-strong bg-ground text-muted group-hover:text-fg"
                                                >
                                                    <Icon name="pencil" size={11} />
                                                </span>
                                            </button>
                                            <div className="flex min-w-0 flex-1 flex-col gap-14">
                                                <TextField label="Name" value={now.name} maxLength={LIMITS.name} placeholder={username} helper="What people and agents call you." onChange={put('name')} />
                                                <TextField label="Username" value={username} mono locked helper={`You sign in with it, and people mention you as @${username}.`} />
                                            </div>
                                        </div>
                                        <TextField label="Other names" value={now.aliases} helper="Nicknames and the like, comma-separated. Agents know these are you." onChange={put('aliases')} />
                                        <Textarea
                                            label="Bio"
                                            rows={3}
                                            maxLength={LIMITS.bio}
                                            value={now.bio}
                                            placeholder="What you do, or what to ask you about."
                                            helper="On your card. Everyone on this Vizier can read it, and so can agents."
                                            onChange={put('bio')}
                                        />
                                    </>
                                )}
                            </Section>
                            {now && (
                                <Section title="For agents" description="Write it once, and every agent knows.">
                                    <Textarea
                                        label="What agents should know about you"
                                        rows={5}
                                        maxLength={LIMITS.notes}
                                        value={now.notes}
                                        placeholder="Your work, how you like answers, where you are."
                                        helper="Every agent you talk to reads this, also one that belongs to someone else and in group chats. It isn’t on your card."
                                        onChange={put('notes')}
                                    />
                                </Section>
                            )}
                            <ConnectedAccounts />
                            <PasswordSection />
                        </Sections>
                    </div>
                    {/* Beside the form where there is room; narrower, the small face in the form is the way to the editor. */}
                    <aside aria-label="Your card" className="sticky top-24 hidden w-240 shrink-0 flex-col gap-14 pt-8 @min-[890px]/profile:flex">
                        <PersonPortrait {...face} name={name} username={username} role={user.role_name} bio={now?.bio.trim()} photoSrc={assetSrc(user.photo)} />
                        <Button icon="pencil" className="w-full" onClick={() => editAvatar(true)}>
                            Change avatar
                        </Button>
                        <p className="type-small text-faint">People see this card when they rest on your name or face.</p>
                    </aside>
                </div>
            </div>
            {dirty && <FormBar message="Your profile has changed." discardLabel="Discard" saving={busy} disabled={over} onSave={() => void save()} onDiscard={() => setDraft({})} />}
            <MyAvatar user={user} open={params.has('avatar')} onClose={() => editAvatar(false)} />
        </PageFrame>
    )
}

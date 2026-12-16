import { Avatar, Skeleton, TextField } from '@vizier/design'
import { useEffect, useState } from 'react'
import { myProfile, saveMyProfile } from '../api/endpoints/auth'
import { ConnectedAccounts } from '../screens/settings/ConnectedAccounts'
import { PasswordSection } from '../screens/settings/PasswordSection'
import { FormBar, Section, Sections } from '../screens/shared/Entries'
import { PageFrame } from '../screens/shared/PageFrame'
import { useSession } from '../stores/session'
import { toast } from '../stores/toasts'

export default function SettingsProfile() {
    const user = useSession((s) => s.user)
    const [aliases, setAliases] = useState<string>()
    const [saved, setSaved] = useState<string>()
    const [busy, setBusy] = useState(false)
    const [problem, setProblem] = useState<string>()

    const show = (names: string[]) => {
        setAliases(names.join(', '))
        setSaved(names.join(', '))
    }

    useEffect(() => {
        myProfile().then(
            (p) => show(p.alias),
            (e) => setProblem(e instanceof Error ? e.message : 'Your profile could not be loaded.')
        )
    }, [])

    const save = async () => {
        if (aliases === undefined) return
        setBusy(true)
        try {
            const p = await saveMyProfile({ alias: aliases.split(',').map((a) => a.trim()).filter(Boolean) })
            show(p.alias)
            toast.success('Profile saved')
        } catch (e) {
            toast.error('Couldn’t save your profile', e instanceof Error ? e.message : undefined)
        } finally {
            setBusy(false)
        }
    }

    return (
        <PageFrame title="Profile" width="column">
            <Sections>
                <Section title="You">
                    <div className="flex items-center gap-16">
                        <Avatar name={user?.username ?? ''} size="lg" square />
                        <div className="flex min-w-0 flex-col gap-2">
                            <span className="truncate type-body-strong text-fg">{user?.username}</span>
                            {user?.role_name && <span className="type-small text-faint">{user.role_name}</span>}
                        </div>
                    </div>
                </Section>
                <ConnectedAccounts />
                <Section title="Other names">
                    {problem ? (
                        <p className="type-small text-failed-text">{problem}</p>
                    ) : aliases === undefined ? (
                        <Skeleton className="h-56" />
                    ) : (
                        <TextField label="Aliases" value={aliases} helper="Other names you go by, comma-separated." onChange={(e) => setAliases(e.target.value)} />
                    )}
                </Section>
                <PasswordSection />
            </Sections>
            {aliases !== saved && (
                <FormBar message="Your other names have changed." discardLabel="Discard" saving={busy} onSave={() => void save()} onDiscard={() => setAliases(saved)} />
            )}
        </PageFrame>
    )
}

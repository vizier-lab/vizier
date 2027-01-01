import { Avatar, type Look } from '@vizier/design'
import type { ComponentProps } from 'react'
import { assetSrc } from '../../lib/fileUrls'
import { usePerson } from '../../stores/people'

/** What a list already says of someone, shown until the app has read them itself. */
export type KnownPerson = { user_id: string; username: string; name?: string; look?: Look | null; photo?: string | null }

/**
 * A person as they are now: what design's components take. Someone without an account, or whose
 * account is gone, keeps the name given and gets a plain face, with no card.
 */
export function useShownPerson({ user_id, username, ...given }: Partial<KnownPerson> & { username: string }) {
    const read = usePerson(user_id)
    if (!user_id || read === null) return { name: given.name ?? username, username }
    const person = read ?? given
    return { userId: user_id, username: read?.username ?? username, name: person.name ?? username, look: person.look, photoSrc: assetSrc(person.photo) }
}

/** A person's face. */
export function PersonFace({ person, ...rest }: { person: Partial<KnownPerson> & { username: string } } & Omit<ComponentProps<typeof Avatar>, 'name' | 'userId' | 'look' | 'src'>) {
    const { name, userId, look, photoSrc } = useShownPerson(person)
    return <Avatar {...rest} square name={userId ? name : person.username} userId={userId} look={look} src={photoSrc} />
}

/** A person's name; resting on it shows their card. */
export function PersonName({ person, className }: { person: Partial<KnownPerson> & { username: string }; className?: string }) {
    const { name, userId } = useShownPerson(person)
    return (
        <span data-person={userId} className={className}>
            {name}
        </span>
    )
}

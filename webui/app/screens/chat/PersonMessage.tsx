import { UserMessage } from '@vizier/design'
import type { ComponentProps } from 'react'
import { useSession } from '../../stores/session'
import { useShownPerson } from '../shared/PersonFace'
import { assetSrc } from '../../lib/fileUrls'

type Props = Omit<ComponentProps<typeof UserMessage>, 'userId' | 'look' | 'seed' | 'avatarSrc'> & {
    /** The account that sent it. Only this says who it is: another account may have the username now. */
    account?: string
    /** The signed-in person wrote it. */
    own?: boolean
    /** What the message itself says of its sender. */
    username?: string
}

/**
 * A person's message with the name and face they have now. `name` is what the platform calls them,
 * and stays for someone without an account; your own in a web conversation says "You".
 */
export function PersonMessage({ account, own, username = '', name, ...message }: Props) {
    const me = useSession((s) => (own ? s.user : null))
    const person = useShownPerson({ user_id: account, username, name: me?.name ?? name, look: me?.look, photo: me?.photo })
    const shown = name === undefined && own ? 'You' : account ? person.name || username : (name ?? username)
    return <UserMessage {...message} name={shown} seed={username || undefined} userId={person.userId} look={person.look} avatarSrc={person.photoSrc ?? assetSrc(me?.photo)} />
}

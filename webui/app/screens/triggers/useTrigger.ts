import { useEffect, useState } from 'react'
import { triggerKinds, type TriggerKind } from '../../api/endpoints/triggers'

export function useTriggerKinds() {
    const [kinds, setKinds] = useState<TriggerKind[] | null>(null)
    useEffect(() => {
        triggerKinds().then(setKinds, () => setKinds([]))
    }, [])
    return kinds
}

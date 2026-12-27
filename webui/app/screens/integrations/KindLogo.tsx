import { IntegrationLogo, PluginIcon, integrationBrands } from '@vizier/design'
import { assetSrc } from '../../lib/fileUrls'

/** Where a plugin's icon is; Vizier has one of its own for a plugin without. */
export const pluginIconSrc = (id: string) => assetSrc(`/integrations/kinds/${encodeURIComponent(id)}/icon`)

/** The logo of a kind: Vizier's own, or the one its plugin brings. */
export function KindLogo({ kind, size = 24 }: { kind: string; size?: number }) {
    return integrationBrands[kind] ? <IntegrationLogo kind={kind} size={size} aria-hidden /> : <PluginIcon src={pluginIconSrc(kind)} size={size} />
}

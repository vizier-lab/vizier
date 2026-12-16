import { ColorField, SettingsFold } from '@vizier/design'
import { ROLE_GROUPS, ROLE_LABEL, rolesIn, type Hex, type Role, type Variant } from '../../lib/themes/roles'

type Props = {
    variant: Variant
    onRole: (role: Role, hex: Hex) => void
    onReset: (role: Role) => void
}

/** Every role, by purpose, each settable on its own. Collapsed: most people never need it. */
export function AdvancedColors({ variant, onRole, onReset }: Props) {
    const own = variant.overridden.length
    return (
        <SettingsFold label="Show every color" summary={own === 0 ? 'All follow the key colors' : `${own} set on ${own === 1 ? 'its' : 'their'} own`} className="-my-8">
            {ROLE_GROUPS.map(({ group, label }) => (
                <section key={group} className="flex flex-col gap-8">
                    <h3 className="type-small-medium text-muted">{label}</h3>
                    <div className="grid gap-12" style={{ gridTemplateColumns: 'repeat(auto-fill, minmax(136px, 1fr))' }}>
                        {rolesIn(group).map((role) => (
                            <ColorField
                                key={role}
                                label={ROLE_LABEL[role]}
                                value={variant.roles[role]}
                                overridden={variant.overridden.includes(role)}
                                onChange={(hex) => onRole(role, hex)}
                                onReset={() => onReset(role)}
                            />
                        ))}
                    </div>
                </section>
            ))}
        </SettingsFold>
    )
}

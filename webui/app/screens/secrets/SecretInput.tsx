import { Dialog, SecretPicker, TextField, Textarea, type TextFieldProps, type TextareaProps } from '@vizier/design'
import { useRef, useState, type ReactNode, type RefObject } from 'react'
import { createPortal } from 'react-dom'
import { findRefs, holdsRef, insertRef, typedAroundRefs } from '../../lib/secretRefs'
import { toast } from '../../stores/toasts'
import { SecretForm } from './SecretForm'
import { useSecretSource } from './SecretsProvider'

/** Which secrets a field uses, or nothing. */
export function secretNote(text: unknown, whose?: string): ReactNode {
    if (!whose || !holdsRef(text)) return undefined
    const names = [...new Set(findRefs(text).map((r) => r.name))]
    return (
        <>
            Uses{' '}
            {names.map((name, i) => (
                <span key={name}>
                    {i > 0 && (i === names.length - 1 ? ' and ' : ', ')}
                    <span className="type-code">{name}</span>
                </span>
            ))}
            {names.length === 1 && `, ${whose}`}.{typedAroundRefs(text) && ' The rest of this field is shown as typed.'}
        </>
    )
}

type PickProps = {
    value: string
    onChange: (value: string) => void
    /** The field it fills, for where the cursor is. */
    input: RefObject<HTMLInputElement | HTMLTextAreaElement | null>
}

/** The key at a secret field's end. Nothing for someone who may not use the secrets. */
export function SecretPick({ value, onChange, input }: PickProps) {
    const source = useSecretSource()
    const [adding, setAdding] = useState(false)
    if (!source?.canUse) return null

    const use = (name: string) => {
        const field = input.current
        onChange(insertRef(value, { scope: source.scope, name }, field?.selectionStart ?? undefined, field?.selectionEnd ?? undefined))
        // After the menu has given the focus back to its button.
        requestAnimationFrame(() => field?.focus())
    }
    return (
        <>
            <SecretPicker names={source.names ?? []} onPick={use} onAdd={() => setAdding(true)} />
            {/* Outside the form this is in: a form can't hold another, and submitting it would reload the page. */}
            {createPortal(
                <Dialog open={adding} title={source.scope === 'global' ? 'Add global secret' : 'Add secret'} confirmLabel="" onConfirm={() => {}} onCancel={() => setAdding(false)}>
                    {adding && (
                        <SecretForm
                            mode="create"
                            onCancel={() => setAdding(false)}
                            onSave={async (name, secret) => {
                                const write = await source.store.set(name, secret)
                                setAdding(false)
                                use(write.secret.name)
                                toast.success(`Secret “${name}” ${write.status === 'created' ? 'created' : 'replaced'}`)
                                void source.reload()
                            }}
                        />
                    )}
                </Dialog>,
                document.body
            )}
        </>
    )
}

type FieldProps = { value: string; onChange: (value: string) => void }

/** A field that holds a secret: typed and masked, or a reference to a stored one, shown as it is. */
export function SecretInput({ value, onChange, helper, invalid, ...rest }: FieldProps & Omit<TextFieldProps, 'value' | 'onChange' | 'type' | 'action'>) {
    const source = useSecretSource()
    const input = useRef<HTMLInputElement>(null)
    return (
        <TextField
            mono
            autoComplete="off"
            spellCheck={false}
            {...rest}
            ref={input}
            type={holdsRef(value) ? 'text' : 'password'}
            value={value}
            invalid={invalid}
            helper={(!invalid && secretNote(value, source?.whose)) || helper}
            onChange={(e) => onChange(e.target.value)}
            action={!rest.readOnly && source?.canUse && <SecretPick value={value} onChange={onChange} input={input} />}
        />
    )
}

/** The same with room for several lines, such as a shell's environment. What is typed shows. */
export function SecretTextarea({ value, onChange, helper, ...rest }: FieldProps & Omit<TextareaProps, 'value' | 'onChange' | 'action'>) {
    const source = useSecretSource()
    const input = useRef<HTMLTextAreaElement>(null)
    return (
        <Textarea
            mono
            {...rest}
            ref={input}
            value={value}
            helper={secretNote(value, source?.whose) || helper}
            onChange={(e) => onChange(e.target.value)}
            action={!rest.readOnly && source?.canUse && <SecretPick value={value} onChange={onChange} input={input} />}
        />
    )
}

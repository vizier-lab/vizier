import type { JsonSchemaObject } from '../../api/frames'

// The few shapes the tools' inputs are written with.

export const object = (properties: Record<string, unknown>, required: string[] = []): JsonSchemaObject => ({
    type: 'object',
    additionalProperties: false,
    properties,
    ...(required.length ? { required } : {}),
})

export const string = (description: string, maxLength?: number) => ({ type: 'string', ...(maxLength ? { maxLength } : {}), description })
export const boolean = (description: string) => ({ type: 'boolean', description })
export const number = (description: string) => ({ type: 'number', description })
export const choice = (values: string[], description: string) => ({ type: 'string', enum: values, description })
export const array = (items: object, description: string, maxItems: number) => ({ type: 'array', items, minItems: 1, maxItems, description })

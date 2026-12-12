import { describe, expect, it } from 'vitest'
import { dreamSummary, readDreamSchedule, writeDreamSchedule } from './dreamSchedule'

describe('dream schedule', () => {
    it('reads a daily and a weekly time', () => {
        expect(readDreamSchedule('0 3 * * *')).toMatchObject({ when: 'night', at: '03:00' })
        expect(readDreamSchedule('30 22 * * 0')).toMatchObject({ when: 'week', at: '22:30' })
    })

    it('keeps any other expression as its own schedule', () => {
        expect(readDreamSchedule('0 */6 * * *')).toMatchObject({ when: 'own', cron: '0 */6 * * *' })
        expect(readDreamSchedule('0 3 1 * *').when).toBe('own')
        expect(readDreamSchedule('99 3 * * *').when).toBe('own')
    })

    it('writes the choice back as cron', () => {
        expect(writeDreamSchedule({ when: 'night', at: '04:15', cron: '' })).toBe('15 4 * * *')
        expect(writeDreamSchedule({ when: 'week', at: '03:00', cron: '' })).toBe('0 3 * * 0')
        expect(writeDreamSchedule({ when: 'own', at: '03:00', cron: '0 */6 * * *' })).toBe('0 */6 * * *')
    })

    it('round-trips a daily time and keeps a weekly one on its day', () => {
        expect(writeDreamSchedule(readDreamSchedule('5 1 * * *'))).toBe('5 1 * * *')
        expect(writeDreamSchedule({ ...readDreamSchedule('0 3 * * 2'), at: '04:00' })).toBe('0 4 * * 2')
    })

    it('says it in words', () => {
        expect(dreamSummary('0 3 * * *')).toBe('Every night, 03:00')
        expect(dreamSummary('0 */6 * * *')).toBe('0 */6 * * *')
    })
})

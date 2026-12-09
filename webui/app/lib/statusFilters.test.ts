// Unit tests for the chat status strip's filters. Run with:
//
//   cd webui && npx vitest run app/lib/statusFilters.test.ts
//
// The strip's panels narrow one list at a time: a query, a filter tab, or both.
// The counts the tabs carry must agree with what the tab then shows.

import { test } from 'vitest'
import assert from 'node:assert/strict'

import type { SessionFileRecord } from '../api/frames.ts'
import {
  fileKinds,
  fileType,
  filterFiles,
} from './statusFilters.ts'

const file = (id: string, filename: string): SessionFileRecord => ({
  id,
  session_slug: 'vizier-webui',
  agent_id: 'a',
  filename,
  mime_type: 'application/octet-stream',
  size: 1024,
  file_id: id,
  added_at: '2026-11-04T09:00:00Z',
})

test('file kinds count by extension, with images as one kind', () => {
  const files = [file('1', 'a.png'), file('2', 'b.jpg'), file('3', 'c.pdf'), file('4', 'd.log')]
  const kinds = fileKinds(files)
  assert.deepEqual(kinds[0], { value: 'images', label: 'images', count: 2 })
  assert.equal(kinds.length, 3)
})

test('the file query matches the name, the type or the sender', () => {
  const files = [file('1', 'report.pdf'), file('2', 'notes.md')]
  assert.equal(filterFiles(files, 'report', null).length, 1)
  assert.equal(filterFiles(files, 'md', null).length, 1)
  assert.equal(filterFiles(files, 'nothing', null).length, 0)
})

test('the file kind tab keeps only that kind', () => {
  const files = [file('1', 'a.png'), file('2', 'b.pdf')]
  assert.equal(filterFiles(files, '', 'images').length, 1)
  assert.equal(filterFiles(files, '', 'pdf').length, 1)
  assert.equal(filterFiles(files, '', null).length, 2)
})

test('a name without an extension is typed by its MIME type, never by its name', () => {
  const png = { ...file('f1', 'artifact-103dde73-45d3'), mime_type: 'image/png' }
  const pdf = { ...file('f2', 'artifact-9f'), mime_type: 'application/pdf' }
  const blob = file('f3', 'artifact-7a')
  assert.equal(fileType(png), 'png')
  assert.equal(fileType(blob), undefined)
  assert.deepEqual(
    fileKinds([png, pdf, blob]).map((k) => k.value),
    ['images', 'other', 'pdf'],
  )
  assert.equal(filterFiles([png, pdf, blob], '', 'images').length, 1)
})

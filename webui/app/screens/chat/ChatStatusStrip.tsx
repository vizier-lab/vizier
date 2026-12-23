import {
  EmptyState,
  FileRow,
  FileTypeTag,
  FilterTabs,
  SearchField,
  StatusPanel,
  StatusStrip,
  TextLink,
  type StatusStripItem,
  type StatusStripItemId,
} from '@vizier/design'
import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react'
import type { DetachedScriptSnapshot, SessionFileRecord, SubagentSnapshot } from '../../api/frames'
import { CHANNEL } from '../../api/endpoints/chat'
import { clearTopicFiles, promoteTopicFile } from '../../api/endpoints/artifacts'
import {
  scriptPending,
  scriptPill,
  scriptsMeta,
  workerPending,
  workerPill,
  workersMeta,
  type Pill,
} from '../../lib/composerStatus'
import { time } from '../../lib/messages'
import { fileSize } from '../../lib/upload'
import { PAGE, fileKinds, fileType, filterFiles } from '../../lib/statusFilters'
import { isConsultation } from '../../lib/subagents'
import { toast } from '../../stores/toasts'
import { FilePreviewDialog } from './FilePreviewDialog'
import { ConfirmDialog } from '../shared/ConfirmDialog'
import { ScriptList, ScriptPanel, WorkerList, WorkerPanel, type WorkSource } from './WorkPanels'

type Props = {
  agentId: string
  topicId: string
  /** The topic's detached scripts. */
  scripts: DetachedScriptSnapshot[]
  /** The workers the topic hired: temporary workers and consultations. */
  workers: SubagentSnapshot[]
  /** The agent's name, for "Waiting for <name>". */
  agentName: string
  /** The conversation's channel, for the reads. */
  channel?: string
  files: SessionFileRecord[]
  canPromote: boolean
  onFilesCleared: () => void
  /** A worker opened from its row in the chat, and its closing. */
  opened?: string | null
  onOpenedClose?: () => void
  /** A `/btw` aside, with a pill of its own until it is closed. `id` changes with each one. */
  aside?: { id: string; content: ReactNode; pending: boolean; onClose: () => void } | null
  /** A phone: the panel is a bottom sheet. */
  sheet?: boolean
}

const TITLES: Record<StatusStripItemId, string> = {
  work: 'Background work',
  subagents: 'Subagents',
  consultations: 'Consultations',
  files: 'Session files',
  btw: 'Side chat',
}

/**
 * The pills above the composer: the work the agent is not yet finished with, and the files the
 * conversation holds. Each opens a panel; a row in it turns the panel into that item.
 */
export function ChatStatusStrip({
  agentId,
  topicId,
  scripts,
  workers,
  agentName,
  channel = CHANNEL,
  files,
  canPromote,
  onFilesCleared,
  opened,
  onOpenedClose,
  aside,
  sheet,
}: Props) {
  const [now, setNow] = useState(() => Date.now())
  const [open, setOpen] = useState<StatusStripItemId | null>(null)
  // The item of the open section's list being read.
  const [item, setItem] = useState<string | null>(null)

  const source: WorkSource = { agentId, topicId, channel, agentName }
  // One list from the server: temporary workers and consultations of other agents.
  const hired = useMemo(() => workers.filter((w) => !isConsultation(w)), [workers])
  const consulted = useMemo(() => workers.filter(isConsultation), [workers])

  const leaveSection = () => {
    setOpen(null)
    setItem(null)
  }
  // A side chat is never saved, so closing it ends it, pill and all. Looking elsewhere does not.
  const close = () => {
    if (open === 'btw') aside?.onClose()
    leaveSection()
    onOpenedClose?.()
  }

  // Leaving the conversation leaves its panel.
  useEffect(leaveSection, [agentId, topicId])
  // What is opened from the chat takes the panel from the section. Only on its arrival: pressing
  // a pill closes it and opens a section in the same breath.
  const taken = !!opened
  useEffect(() => {
    if (taken) leaveSection()
  }, [taken])
  // A new side question comes up open.
  useEffect(() => {
    if (!aside) return setOpen((was) => (was === 'btw' ? null : was))
    onOpenedClose?.()
    setItem(null)
    setOpen('btw')
  }, [aside?.id])

  // A row never leaves an open panel because its work ended: what was listed stays until it closes.
  const listed = useRef(new Set<string>())
  if (!open) listed.current.clear()
  const keep = <T extends { id: string }>(all: T[], pending: (x: T) => boolean) => {
    const shown = all.filter((x) => pending(x) || listed.current.has(x.id))
    for (const x of shown) listed.current.add(x.id)
    return shown
  }

  const ticking =
    !!opened || scripts.some((s) => s.state === 'running') || workers.some((w) => w.state === 'running' || w.state === 'asking')
  useEffect(() => {
    if (!ticking) return
    setNow(Date.now())
    const t = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(t)
  }, [ticking])

  const counted: [StatusStripItemId, StatusStripItem['icon'], Pill][] = [
    ['work', 'briefcase', scriptPill(scripts)],
    ['subagents', 'agent', workerPill(hired)],
    ['consultations', 'consult', workerPill(consulted)],
    ['files', 'attach', { count: files.length }],
  ]
  // Only what has something to show, and the open one until it is closed.
  const items: StatusStripItem[] = counted
    .filter(([id, , pill]) => pill.count > 0 || open === id)
    .map(([id, icon, pill]) => ({ id, icon, label: TITLES[id], count: pill.count, state: pill.state }))
  if (aside) items.push({ id: 'btw', text: '/btw', label: TITLES.btw, state: aside.pending ? 'running' : undefined })

  const back = item ? () => setItem(null) : undefined

  const sectionPanel = (section: StatusStripItemId) => {
    if (section === 'btw')
      return (
        aside && (
          <StatusPanel title="/btw" meta="never saved" label="Side chat" onClose={close}>
            {aside.content}
          </StatusPanel>
        )
      )
    if (section === 'files')
      return (
        <FilesPanel
          agentId={agentId}
          topicId={topicId}
          channel={channel}
          files={files}
          canPromote={canPromote}
          onFilesCleared={onFilesCleared}
          onClose={close}
        />
      )
    if (section === 'work') {
      const script = item ? scripts.find((s) => s.id === item) : undefined
      if (script) return <ScriptPanel source={source} script={script} now={now} onBack={back} onClose={close} />
      return (
        <StatusPanel title={TITLES.work} meta={scriptsMeta(scripts) || 'finished'} onClose={close}>
          <ScriptList source={source} scripts={keep(scripts, scriptPending)} now={now} onOpen={setItem} />
        </StatusPanel>
      )
    }
    const all = section === 'subagents' ? hired : consulted
    if (item)
      return (
        <WorkerPanel
          key={item}
          source={source}
          id={item}
          snapshot={all.find((w) => w.id === item)}
          now={now}
          onBack={back}
          onClose={close}
        />
      )
    return (
      <StatusPanel title={TITLES[section]} meta={workersMeta(all) || 'finished'} onClose={close}>
        <WorkerList source={source} workers={keep(all, workerPending)} now={now} onOpen={setItem} />
      </StatusPanel>
    )
  }

  const panel = opened ? (
    <WorkerPanel
      key={opened}
      source={source}
      id={opened}
      snapshot={workers.find((w) => w.id === opened)}
      now={now}
      onClose={close}
    />
  ) : open ? (
    sectionPanel(open)
  ) : null

  return (
    <StatusStrip
      items={items}
      open={taken ? null : open}
      onToggle={(id) => {
        if (id === null) return close()
        onOpenedClose?.()
        setItem(null)
        setOpen(id)
      }}
      panel={panel}
      onClose={close}
      onBack={taken ? undefined : back}
      // A press beside it, such as back into the message box, must not lose the answer.
      persistent={open === 'btw' && !taken}
      sheet={sheet}
    />
  )
}

function FilesPanel({
  agentId,
  topicId,
  channel,
  files,
  canPromote,
  onFilesCleared,
  onClose,
}: {
  agentId: string
  topicId: string
  channel: string
  files: SessionFileRecord[]
  canPromote: boolean
  onFilesCleared: () => void
  onClose: () => void
}) {
  const [query, setQuery] = useState('')
  const [kind, setKind] = useState<string | null>(null)
  const [preview, setPreview] = useState<number | null>(null)
  const [confirmClear, setConfirmClear] = useState(false)
  const [clearing, setClearing] = useState(false)
  const kinds = useMemo(() => fileKinds(files), [files])
  const rows = useMemo(() => filterFiles(files, query, kind), [files, query, kind])

  const doClear = async () => {
    setClearing(true)
    try {
      const result = await clearTopicFiles(agentId, channel, topicId)
      toast.success(`Cleared ${result.removed} session files.`)
      setConfirmClear(false)
      onFilesCleared()
    } catch (e) {
      toast.error("Couldn't clear session files", e instanceof Error ? e.message : undefined)
    } finally {
      setClearing(false)
    }
  }

  const doPromote = async (filename: string) => {
    try {
      await promoteTopicFile(agentId, channel, topicId, { filename })
      toast.success(`Promoted "${filename}" to artifacts.`)
    } catch (e) {
      toast.error("Couldn't promote the file", e instanceof Error ? e.message : undefined)
    }
  }

  return (
    <StatusPanel
      title={TITLES.files}
      meta={`${files.length}`}
      onClose={onClose}
      search={
        <SearchField
          value={query}
          onValueChange={setQuery}
          aria-label="Search session files"
          placeholder="Search files..."
          count={rows.length}
        />
      }
      tabs={
        <FilterTabs
          aria-label="Filter session files by kind"
          value={kind ?? 'all'}
          onChange={(v) => setKind(v === 'all' ? null : v)}
          options={[
            { value: 'all', label: 'All', count: files.length },
            ...kinds.slice(0, 4).map((k) => ({ value: k.value, label: k.label, count: k.count })),
          ]}
        />
      }
      footer={
        files.length > 0 ? (
          <TextLink tone="danger" onClick={() => setConfirmClear(true)}>
            Clear all files...
          </TextLink>
        ) : undefined
      }
    >
      {rows.length === 0 ? (
        <EmptyState
          kind="empty"
          icon="attach"
          title="No files yet"
          message="Files the agent makes or you attach appear here."
        />
      ) : (
        <ul className="flex flex-col">
          {rows.slice(0, PAGE).map((row) => (
            <li key={row.key}>
              <FileRow
                name={row.file.filename}
                size={fileSize(row.file.size)}
                subtitle={`${row.file.sender ? `${row.file.sender} - ` : ''}${time(row.file.added_at)}`}
                onSelect={() => setPreview(files.indexOf(row.file))}
                actions={
                  <span className="flex items-center gap-8">
                    {canPromote && <TextLink onClick={() => void doPromote(row.file.filename)}>Promote</TextLink>}
                    <FileTypeTag file={fileType(row.file) ?? 'file'} />
                  </span>
                }
              />
            </li>
          ))}
        </ul>
      )}
      {preview !== null && files[preview] && (
        <FilePreviewDialog files={files} index={preview} onIndex={setPreview} onClose={() => setPreview(null)} />
      )}
      <ConfirmDialog
        open={confirmClear}
        title="Clear session files?"
        removes={files.map((f) => f.filename)}
        message={`This removes ${files.length} files from this conversation. Artifacts are unaffected. Older messages or memories that reference these files will no longer open them.`}
        confirmLabel="Clear session files"
        busy={clearing}
        onConfirm={() => void doClear()}
        onCancel={() => setConfirmClear(false)}
      />
    </StatusPanel>
  )
}

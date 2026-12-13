import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import CodeMirror from '@uiw/react-codemirror'
import { keymap } from '@codemirror/view'
import {
  addFocusBlock,
  focusIconThumbnails,
  listFocusFiles,
  readFocusBlock,
  readFocusFile,
  readFocusLoc,
  saveFocusBlock,
  saveFocusEdit,
} from '../../api'
import { pdxExtensions } from '../../editor/pdx'
import type { FocusLoc, FocusTree, Focus, RawEntry } from '../../types'
import { CloseIcon, FitIcon, MinusIcon, PlusIcon } from '../map/Icons'

const NODE_W = 160
const NODE_H = 56
const GAP_X = 220
const GAP_Y = 90

type Mode = 'view' | 'edit'

type Props = {
  root: string
  baseGame: string | null
  dependencyRoots?: string[]
  onExit: () => void
  onOpenFile?: (path: string) => void
}

const EMPTY_DEPENDENCY_ROOTS: string[] = []

export default function FocusWorkspace({ root, baseGame, dependencyRoots = EMPTY_DEPENDENCY_ROOTS, onExit, onOpenFile }: Props) {
  const { t } = useTranslation()
  const [files, setFiles] = useState<string[]>([])
  const [filePath, setFilePath] = useState<string>('')
  const [tree, setTree] = useState<FocusTree | null>(null)
  const [iconUrls, setIconUrls] = useState<Record<string, string>>({})
  const [iconsLoaded, setIconsLoaded] = useState(false)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [notice, setNotice] = useState<string | null>(null)
  const [mode, setMode] = useState<Mode>('view')
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const [adding, setAdding] = useState(false)
  const [saving, setSaving] = useState(false)
  const [graphFilter, setGraphFilter] = useState('')
  const [loc, setLoc] = useState<FocusLoc | null>(null)
  const [locLoading, setLocLoading] = useState(false)
  const [viewCodeOpen, setViewCodeOpen] = useState(false)
  const [code, setCode] = useState('')
  const [codeLoaded, setCodeLoaded] = useState(false)
  const [codeDirty, setCodeDirty] = useState(false)
  const [codeSaving, setCodeSaving] = useState(false)
  const [codeError, setCodeError] = useState<string | null>(null)
  const [view, setView] = useState({ scale: 1, x: 0, y: 0 })
  const [dragging, setDragging] = useState(false)
  const [dragStart, setDragStart] = useState({ x: 0, y: 0, vx: 0, vy: 0 })
  const viewportRef = useRef<HTMLDivElement>(null)
  const dragNodeRef = useRef<{
    id: string
    startX: number
    startY: number
    origX: number
    origY: number
    dx: number
    dy: number
    moved: boolean
  } | null>(null)
  const [dragDelta, setDragDelta] = useState<{ id: string; dx: number; dy: number } | null>(null)
  const suppressClickRef = useRef(false)
  const codeRequestRef = useRef(0)

  useEffect(() => {
    let cancelled = false
    const sprites = [...new Set(tree?.focuses.map((focus) => focus.icon).filter((icon): icon is string => !!icon) ?? [])]
    setIconUrls({})
    setIconsLoaded(false)
    if (sprites.length === 0) {
      setIconsLoaded(true)
      return
    }
    void focusIconThumbnails(root, baseGame, sprites, dependencyRoots)
      .then((thumbnails) => {
        if (cancelled) return
        const urls: Record<string, string> = {}
        for (const [sprite, bytes] of Object.entries(thumbnails)) {
          if (bytes?.length) urls[sprite] = URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: 'image/png' }))
        }
        setIconUrls(urls)
        setIconsLoaded(true)
      })
      .catch(() => {
        if (!cancelled) setIconsLoaded(true)
      })
    return () => {
      cancelled = true
    }
  }, [tree, root, baseGame, dependencyRoots])

  useEffect(() => () => {
    for (const url of Object.values(iconUrls)) URL.revokeObjectURL(url)
  }, [iconUrls])

  const loadFile = useCallback(
    async (relative: string) => {
      setLoading(true)
      setError(null)
      setNotice(null)
      setSelectedId(null)
      setAdding(false)
      try {
        const data = await readFocusFile(root, relative, dependencyRoots)
        setTree(data)
      } catch (cause) {
        setError(String(cause))
      } finally {
        setLoading(false)
      }
    },
    [root, dependencyRoots],
  )

  useEffect(() => {
    ;(async () => {
      setLoading(true)
      setError(null)
      try {
        const list = await listFocusFiles(root, dependencyRoots)
        setFiles(list)
        if (list.length === 0) {
          setError(t('focus.noFiles', 'No focus files found in common/national_focus/'))
          setLoading(false)
          return
        }
        setFilePath(list[0])
        const data = await readFocusFile(root, list[0], dependencyRoots)
        setTree(data)
      } catch (cause) {
        setError(String(cause))
      } finally {
        setLoading(false)
      }
    })()
  }, [root, dependencyRoots, t])

  const byId = useMemo(() => {
    const map = new Map<string, Focus>()
    tree?.focuses.forEach((f) => map.set(f.id, f))
    return map
  }, [tree])

  const mutexPairs = useMemo(() => {
    if (!tree) return [] as [Focus, Focus][]
    const seen = new Set<string>()
    const pairs: [Focus, Focus][] = []
    for (const f of tree.focuses) {
      for (const mid of f.mutuallyExclusive) {
        const other = byId.get(mid)
        if (!other || other.id === f.id) continue
        const key = [f.id, other.id].sort().join('|')
        if (seen.has(key)) continue
        seen.add(key)
        pairs.push([f, other])
      }
    }
    return pairs
  }, [tree, byId])

  // Focuses unreachable from any root (empty prerequisite) following
  // prerequisite edges — usually a sign of a broken/cyclic chain.
  const unreachable = useMemo(() => {
    if (!tree) return new Set<string>()
    const children = new Map<string, string[]>()
    const roots: string[] = []
    for (const f of tree.focuses) {
      if (f.prerequisite.length === 0) roots.push(f.id)
      for (const pid of f.prerequisite) {
        if (!byId.has(pid)) continue
        const list = children.get(pid) ?? []
        list.push(f.id)
        children.set(pid, list)
      }
    }
    const seen = new Set<string>()
    const queue = [...roots]
    while (queue.length > 0) {
      const id = queue.pop() as string
      if (seen.has(id)) continue
      seen.add(id)
      for (const child of children.get(id) ?? []) queue.push(child)
    }
    return new Set(
      tree.focuses.map((f) => f.id).filter((id) => !seen.has(id)),
    )
  }, [tree, byId])

  const graphNeedle = graphFilter.trim().toLowerCase()
  const isDim = useCallback(
    (f: Focus) => graphNeedle.length > 0 && !f.id.toLowerCase().includes(graphNeedle),
    [graphNeedle],
  )

  function missingRefs(f: Focus): string[] {
    return [...f.prerequisite, ...f.mutuallyExclusive].filter((id) => !byId.has(id))
  }

  const selected = selectedId ? byId.get(selectedId) ?? null : null

  // ---- localisation preview ----
  useEffect(() => {
    setLoc(null)
    if (!selectedId) return
    let cancelled = false
    setLocLoading(true)
    readFocusLoc(root, baseGame, selectedId, dependencyRoots)
      .then((data) => {
        if (!cancelled) setLoc(data)
      })
      .catch(() => {
        /* localisation is best effort */
      })
      .finally(() => {
        if (!cancelled) setLocLoading(false)
      })
    return () => {
      cancelled = true
    }
  }, [selectedId, root, baseGame, dependencyRoots])

  // ---- code editor state ----
  function resetCodeEditor() {
    codeRequestRef.current += 1
    setCode('')
    setCodeLoaded(false)
    setCodeDirty(false)
    setCodeError(null)
  }

  function newFocusTemplate(): string {
    const maxY = (tree?.focuses.reduce((max, f) => Math.max(max, f.y), -1) ?? -1) + 1
    const stem = (filePath.split('/').pop()?.replace(/\.txt$/i, '') ?? '').toUpperCase()
    const prefix = /^[A-Z0-9]{2,5}$/.test(stem) ? stem : 'NEW'
    const used = new Set(tree?.focuses.map((f) => f.id) ?? [])
    let serial = (tree?.focuses.length ?? 0) + 1
    let id = `${prefix}_focus_${serial}`
    while (used.has(id)) {
      serial += 1
      id = `${prefix}_focus_${serial}`
    }
    return `\tfocus = {\n\t\tid = ${id}\n\t\tx = 0\n\t\ty = ${maxY}\n\t\tcost = 10\n\t}`
  }

  async function loadBlock(id: string) {
    if (!filePath) return
    setCodeError(null)
    const request = ++codeRequestRef.current
    try {
      const text = await readFocusBlock(root, filePath, id, dependencyRoots)
      if (request !== codeRequestRef.current) return
      setCode(text)
      setCodeLoaded(true)
    } catch (cause) {
      if (request === codeRequestRef.current) setCodeError(String(cause))
    }
  }

  // In edit mode the code editor opens automatically for the selected
  // focus (or the new-focus template). In view mode it stays manual.
  useEffect(() => {
    resetCodeEditor()
    setViewCodeOpen(false)
    if (!filePath) return
    if (mode === 'edit') {
      if (adding) {
        setCode(newFocusTemplate())
        setCodeLoaded(true)
      } else if (selectedId) {
        void loadBlock(selectedId)
      }
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mode, adding, selectedId, filePath])

  const codeExtensions = useMemo(
    () => [
      ...pdxExtensions,
      keymap.of([
        {
          key: 'Mod-s',
          run: () => {
            void saveCodeRef.current()
            return true
          },
        },
      ]),
    ],
    [],
  )
  const saveCodeRef = useRef<() => Promise<void>>(async () => {})
  useEffect(() => {
    saveCodeRef.current = saveCode
  })

  // ---- graph layout ----
  const graphBounds = useMemo(() => {
    if (!tree) return { minX: 0, minY: 0, maxX: 0, maxY: 0 }
    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity
    for (const f of tree.focuses) {
      const x = f.x * GAP_X
      const y = f.y * GAP_Y
      minX = Math.min(minX, x)
      minY = Math.min(minY, y - 42)
      maxX = Math.max(maxX, x + NODE_W)
      maxY = Math.max(maxY, y + NODE_H)
    }
    return { minX, minY, maxX, maxY }
  }, [tree])

  const fit = useCallback(() => {
    const b = graphBounds
    const el = viewportRef.current
    if (!el) {
      setView({ scale: 1, x: -b.minX - 40, y: -b.minY - 40 })
      return
    }
    const { width, height } = el.getBoundingClientRect()
    const bw = Math.max(1, b.maxX - b.minX)
    const bh = Math.max(1, b.maxY - b.minY)
    const scale = Math.min((width - 80) / bw, (height - 80) / bh, 1.5)
    const clamped = Math.max(0.15, scale)
    setView({
      scale: clamped,
      x: (width - bw * clamped) / 2 - b.minX * clamped,
      y: (height - bh * clamped) / 2 - b.minY * clamped,
    })
  }, [graphBounds])

  useEffect(() => {
    if (tree) {
      const raf = requestAnimationFrame(fit)
      return () => cancelAnimationFrame(raf)
    }
  }, [tree, fit])

  function zoomBy(factor: number, clientX?: number, clientY?: number) {
    const viewport = viewportRef.current
    if (!viewport) {
      setView((v) => ({ ...v, scale: Math.max(0.2, Math.min(3, v.scale * factor)) }))
      return
    }
    const bounds = viewport.getBoundingClientRect()
    const anchorX = (clientX ?? bounds.left + bounds.width / 2) - bounds.left
    const anchorY = (clientY ?? bounds.top + bounds.height / 2) - bounds.top
    setView((v) => {
      const scale = Math.max(0.2, Math.min(3, v.scale * factor))
      const graphX = (anchorX - v.x) / v.scale
      const graphY = (anchorY - v.y) / v.scale
      return {
        scale,
        x: anchorX - graphX * scale,
        y: anchorY - graphY * scale,
      }
    })
  }

  function handlePointerDown(e: React.PointerEvent) {
    if (e.button !== 0) return
    setDragging(true)
    setDragStart({ x: e.clientX, y: e.clientY, vx: view.x, vy: view.y })
  }

  function handleWheel(e: React.WheelEvent) {
    e.preventDefault()
    zoomBy(e.deltaY < 0 ? 1.1 : 1 / 1.1, e.clientX, e.clientY)
  }

  function handlePointerMove(e: React.PointerEvent) {
    const nodeDrag = dragNodeRef.current
    if (nodeDrag) {
      const dx = (e.clientX - nodeDrag.startX) / view.scale
      const dy = (e.clientY - nodeDrag.startY) / view.scale
      nodeDrag.dx = dx
      nodeDrag.dy = dy
      if (Math.abs(dx) > 4 || Math.abs(dy) > 4) nodeDrag.moved = true
      if (nodeDrag.moved) setDragDelta({ id: nodeDrag.id, dx, dy })
      return
    }
    if (!dragging) return
    setView((v) => ({ ...v, x: dragStart.vx + (e.clientX - dragStart.x), y: dragStart.vy + (e.clientY - dragStart.y) }))
  }

  function handlePointerUp() {
    const nodeDrag = dragNodeRef.current
    dragNodeRef.current = null
    setDragDelta(null)
    setDragging(false)
    if (!nodeDrag || !nodeDrag.moved || !filePath) return
    suppressClickRef.current = true
    const focus = byId.get(nodeDrag.id)
    if (!focus) return
    const graphX = nodeDrag.origX + nodeDrag.dx
    const graphY = nodeDrag.origY + nodeDrag.dy
    const nx = Math.max(0, Math.round(graphX / GAP_X))
    const ny = Math.max(0, Math.round(graphY / GAP_Y))
    if (nx === focus.x && ny === focus.y) return
    void saveFocusEdit(root, filePath, {
      id: nodeDrag.id,
      action: 'update',
      x: nx,
      y: ny,
    }, dependencyRoots)
      .then((updated) => {
        setTree(updated)
        setNotice(t('focus.moved', 'Focus position saved'))
      })
      .catch((cause) => setError(String(cause)))
  }

  function handleNodePointerDown(e: React.PointerEvent, focus: Focus) {
    if (mode !== 'edit' || e.button !== 0) return
    e.stopPropagation()
    setSelectedId(focus.id)
    setAdding(false)
    try {
      viewportRef.current?.setPointerCapture(e.pointerId)
    } catch {
      // Synthetic pointers cannot be captured.
    }
    dragNodeRef.current = {
      id: focus.id,
      startX: e.clientX,
      startY: e.clientY,
      origX: focus.x * GAP_X,
      origY: focus.y * GAP_Y,
      dx: 0,
      dy: 0,
      moved: false,
    }
  }

  // ---- actions ----
  function startAdd() {
    setAdding(true)
    setSelectedId(null)
    setViewCodeOpen(false)
  }

  function toggleEditMode() {
    const nextMode = mode === 'view' ? 'edit' : 'view'
    if (nextMode === 'view' && (codeDirty || adding)) {
      if (!window.confirm(t('focus.discardUnsaved', 'Discard unsaved focus changes?'))) return
    }
    if (nextMode === 'view' && adding) setAdding(false)
    setMode(nextMode)
  }

  function cancelPanel() {
    if (adding) {
      setAdding(false)
      return
    }
    if (selectedId) {
      setViewCodeOpen(false)
      if (mode === 'edit') {
        resetCodeEditor()
        void loadBlock(selectedId)
      }
    } else {
      setSelectedId(null)
    }
  }

  function closePanel() {
    if (codeSaving) return
    if (codeDirty && !window.confirm(t('focus.discardUnsaved', 'Discard unsaved focus changes?'))) return
    setAdding(false)
    setSelectedId(null)
    setViewCodeOpen(false)
    resetCodeEditor()
  }

  async function saveCode() {
    if (!filePath || codeSaving || !codeLoaded) return
    setCodeSaving(true)
    setCodeError(null)
    try {
      if (adding) {
        const id = /(?:^|\n)\s*id\s*=\s*([A-Za-z_][A-Za-z0-9_]*)/.exec(code)?.[1]
        if (!id) {
          setCodeError(t('focus.invalidId', 'Invalid focus id'))
          return
        }
        const updated = await addFocusBlock(root, filePath, code, dependencyRoots)
        setTree(updated)
        setAdding(false)
        setSelectedId(id)
        setNotice(t('focus.added', 'Focus added'))
      } else if (selected) {
        const updated = await saveFocusBlock(root, filePath, selected.id, code, dependencyRoots)
        setTree(updated)
        setCodeDirty(false)
        setNotice(t('focus.codeSaved', 'Focus code saved'))
      }
    } catch (cause) {
      setCodeError(String(cause))
    } finally {
      setCodeSaving(false)
    }
  }

  async function deleteSelected() {
    if (!selected || !filePath || saving) return
    if (!window.confirm(t('focus.confirmDelete', { id: selected.id }))) return
    setSaving(true)
    setError(null)
    try {
      const updated = await saveFocusEdit(root, filePath, {
        id: selected.id,
        action: 'delete',
      }, dependencyRoots)
      setTree(updated)
      setSelectedId(null)
      resetCodeEditor()
      setNotice(t('focus.deleted', 'Focus deleted'))
    } catch (cause) {
      setError(String(cause))
    } finally {
      setSaving(false)
    }
  }

  // ---- svg helpers ----
  function renderEdge(from: Focus, to: Focus) {
    const x1 = from.x * GAP_X + NODE_W / 2
    const y1 = from.y * GAP_Y + NODE_H
    const x2 = to.x * GAP_X + NODE_W / 2
    const y2 = to.y * GAP_Y
    const midY = y1 + (y2 - y1) * 0.5
    return (
      <path
        key={`${from.id}-${to.id}`}
        d={`M${x1},${y1} C${x1},${midY} ${x2},${midY} ${x2},${y2}`}
        fill="none"
        stroke="#4a5568"
        strokeWidth={2}
        markerEnd="url(#arrowhead)"
      />
    )
  }

  function renderMutexEdge(a: Focus, b: Focus) {
    const x1 = a.x * GAP_X + NODE_W / 2
    const y1 = a.y * GAP_Y + NODE_H / 2
    const x2 = b.x * GAP_X + NODE_W / 2
    const y2 = b.y * GAP_Y + NODE_H / 2
    const mx = (x1 + x2) / 2
    const my = (y1 + y2) / 2
    const dx = x2 - x1
    const dy = y2 - y1
    const len = Math.hypot(dx, dy) || 1
    const bow = Math.min(60, len * 0.2)
    const cx = mx - (dy / len) * bow
    const cy = my + (dx / len) * bow
    return (
      <path
        key={`mutex-${a.id}-${b.id}`}
        d={`M${x1},${y1} Q${cx},${cy} ${x2},${y2}`}
        fill="none"
        stroke="#e05a56"
        strokeWidth={1.5}
        strokeDasharray="6 4"
        opacity={0.65}
      />
    )
  }

  const editorVisible =
    adding || (mode === 'edit' && selected !== null) || (mode === 'view' && viewCodeOpen && selected !== null)
  const editorEditable = adding || mode === 'edit'

  function renderEditor() {
    return (
      <div className="focus-code-section">
        {editorEditable && (
          <div className="focus-code-toolbar">
            <span className="spacer" />
            <button className="btn small" onClick={cancelPanel} disabled={codeSaving}>
              {t('focus.cancel', 'Cancel')}
            </button>
            <button
              className="btn small primary"
              onClick={() => void saveCode()}
              disabled={!codeDirty && !adding || codeSaving || !codeLoaded}
            >
              {codeSaving ? '…' : adding ? t('focus.addFocus', 'Add focus') : t('focus.saveCode', 'Save code')}
            </button>
          </div>
        )}
        {codeError && <div className="notice error small">{codeError}</div>}
        {!codeLoaded && !codeError ? (
          <div className="focus-code-loading muted small">{t('common.loading', 'Loading…')}</div>
        ) : (
          <div className="focus-code-editor">
            <CodeMirror
              value={code}
              height="280px"
              theme="none"
              extensions={codeExtensions}
              editable={editorEditable}
              onChange={(value) => {
                setCode(value)
                setCodeDirty(true)
              }}
            />
          </div>
        )}
      </div>
    )
  }

  function renderRefList(
    label: string,
    ids: string[],
    badgeMutual: boolean,
  ) {
    if (ids.length === 0) return null
    return (
      <div className="focus-field">
        <label>
          {label}
          {badgeMutual && <span className="badge warn">{t('focus.mutuallyExclusive')}</span>}
        </label>
        <ul className="focus-list">
          {ids.map((pid) => {
            const p = byId.get(pid)
            return p ? (
              <li key={pid} className="focus-list-item">
                <button onClick={() => setSelectedId(pid)}>
                  {p.id.replace(/^[A-Z0-9]+_/, '')}
                </button>
              </li>
            ) : (
              <li key={pid} className="focus-list-item muted">{pid}</li>
            )
          })}
        </ul>
      </div>
    )
  }

  return (
    <div
      className="focus-workspace"
      onContextMenu={(e) => e.preventDefault()}
    >
      <div className="focus-topbar">
        <div className="focus-brand">
          <div className="brand-mark">MF</div>
          <div>
            <div className="brand-name">{t('modules.focus.title')}</div>
            <div className="brand-sub">{filePath || t('focus.loading')}</div>
          </div>
        </div>
        <div className="focus-topbar-right">
          <input
            className="input focus-graph-filter"
            placeholder={t('focus.filterGraph', 'Filter…')}
            value={graphFilter}
            onChange={(e) => setGraphFilter(e.target.value)}
          />
          {files.length > 1 && (
            <select
              className="focus-tag-select"
              value={filePath}
              onChange={(e) => {
                setFilePath(e.target.value)
                void loadFile(e.target.value)
              }}
              title={t('focus.selectFile', 'Focus file')}
            >
              {files.map((file) => (
                <option key={file} value={file}>
                  {file}
                </option>
              ))}
            </select>
          )}
          {tree && (
            <>
              <span className="focus-count">{t('focus.focusCount', { n: tree.focuses.length })}</span>
            </>
          )}
        </div>
      </div>

      {tree && (
        <div
          ref={viewportRef}
          className="focus-viewport"
          onWheel={handleWheel}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerLeave={handlePointerUp}
          style={{ cursor: dragging ? 'grabbing' : 'grab' }}
        >
          <svg className="focus-svg">
            <defs>
              <marker id="arrowhead" markerWidth="10" markerHeight="7" refX="10" refY="3.5" orient="auto">
                <polygon points="0 0, 10 3.5, 0 7" fill="#4a5568" />
              </marker>
            </defs>
            <g transform={`translate(${view.x},${view.y}) scale(${view.scale})`}>
              {mutexPairs.map(([a, b]) => renderMutexEdge(a, b))}
              {tree.focuses.map((f) => {
                const prerequisites = f.prerequisite.map((pid) => byId.get(pid)).filter(Boolean) as Focus[]
                return (
                  <g key={f.id} opacity={isDim(f) ? 0.15 : 1}>
                    {prerequisites.map((p) => renderEdge(p, f))}
                  </g>
                )
              })}
              {tree.focuses.map((f) => {
                const isSelected = f.id === selectedId
                const dragged = dragDelta?.id === f.id ? dragDelta : null
                return (
                  <g
                    key={f.id}
                    className={`focus-node ${isSelected ? 'selected' : ''}`}
                    opacity={isDim(f) ? 0.2 : 1}
                    onPointerDown={(e) => handleNodePointerDown(e, f)}
                    onClick={(e) => {
                      e.stopPropagation()
                      if (suppressClickRef.current) {
                        suppressClickRef.current = false
                        return
                      }
                      setSelectedId(f.id)
                      setAdding(false)
                    }}
                    style={{ cursor: 'pointer' }}
                    transform={`translate(${f.x * GAP_X + (dragged?.dx ?? 0)},${f.y * GAP_Y + (dragged?.dy ?? 0)})`}
                  >
                    <title>{f.id}</title>
                    {f.icon && iconUrls[f.icon] ? (
                      <image
                        className="focus-node-icon"
                        href={iconUrls[f.icon]}
                        x={(NODE_W - 32) / 2}
                        y={-38}
                        width={32}
                        height={32}
                        preserveAspectRatio="xMidYMid meet"
                      >
                        <title>{f.icon}</title>
                      </image>
                    ) : f.icon && iconsLoaded ? (
                      <g className="focus-node-icon-missing" transform={`translate(${NODE_W / 2},-22)`}>
                        <circle r={12} />
                        <text y={4} textAnchor="middle">?</text>
                        <title>{t('focus.iconMissing', { icon: f.icon })}</title>
                      </g>
                    ) : null}
                    <rect
                      width={NODE_W}
                      height={NODE_H}
                      rx={8}
                      fill={isSelected ? '#2d3748' : '#1a202c'}
                      stroke={isSelected ? '#e05a56' : '#4a5568'}
                      strokeWidth={isSelected ? 2 : 1}
                    />
                    <text
                      x={NODE_W / 2}
                      y={20}
                      textAnchor="middle"
                      fill="#e7eaf0"
                      fontSize={11}
                      fontWeight={600}
                    >
                      {(() => {
                        const id = f.id.replace(/^[A-Z0-9]+_/, '')
                        return id.length > 22 ? `${id.slice(0, 21)}…` : id
                      })()}
                    </text>
                    <text x={NODE_W / 2} y={38} textAnchor="middle" fill="#6b7689" fontSize={10}>
                      {t('focus.cost', { n: f.cost })}
                    </text>
                    {f.mutuallyExclusive.length > 0 && (
                      <line x1={0} y1={NODE_H} x2={NODE_W} y2={NODE_H} stroke="#e05a56" strokeWidth={1} strokeDasharray="3,3" />
                    )}
                  </g>
                )
              })}
            </g>
          </svg>

          <div className="focus-zoom">
            <button className="focus-zoom-btn" onClick={() => zoomBy(1.3)} title={t('focus.zoomIn')}>
              <PlusIcon size={16} />
            </button>
            <button className="focus-zoom-btn" onClick={() => zoomBy(1 / 1.3)} title={t('focus.zoomOut')}>
              <MinusIcon size={16} />
            </button>
            <button className="focus-zoom-btn" onClick={fit} title={t('focus.fit')}>
              <FitIcon size={16} />
            </button>
          </div>
        </div>
      )}

      {(selected || adding) && (
        <aside className="focus-panel">
          <header className="focus-panel-head">
            <div>
              <h2 title={adding ? undefined : selected?.id}>
                {adding
                  ? t('focus.newFocus', 'New focus')
                  : selected?.id.replace(/^[A-Z0-9]+_/, '')}
              </h2>
              <div className="focus-panel-sub">
                <span className="mono">{filePath}</span>
                {mode === 'edit' && !adding && (
                  <span className="badge">{t('focus.modeEdit', 'Edit')}</span>
                )}
              </div>
            </div>
            <div className="focus-panel-head-actions">
              {mode === 'edit' && selected && !adding && (
                <button
                  className="btn small danger"
                  onClick={() => void deleteSelected()}
                  disabled={saving || codeSaving || codeDirty}
                  title={t('focus.deleteSelectedHint', 'Delete the selected focus')}
                >
                  {t('focus.deleteSelected', 'Delete')}
                </button>
              )}
              {onOpenFile && (
                <button
                  className="btn small"
                  onClick={() => onOpenFile(filePath)}
                  title={t('focus.openInFiles', 'Open file in editor')}
                >
                  {t('focus.openInFilesShort', 'File')}
                </button>
              )}
              <button className="icon-btn" onClick={closePanel}>
                <CloseIcon size={16} />
              </button>
            </div>
          </header>

          <div className="focus-panel-body">
            {editorVisible && renderEditor()}

            {selected && !adding && (
              <>
                {(locLoading || loc?.title || loc?.desc) && (
                  <div className="focus-loc">
                    {locLoading && <div className="muted small">{t('common.loading', 'Loading…')}</div>}
                    {loc?.title && <div className="focus-loc-title">{loc.title}</div>}
                    {loc?.desc && <div className="focus-loc-desc">{loc.desc}</div>}
                  </div>
                )}

                <div className="focus-field">
                  <label>{t('focus.costLabel', 'Cost')}</label>
                  <div className="mono focus-icon">{t('focus.cost', { n: selected.cost })}</div>
                </div>

                {selected.icon && (
                  <div className="focus-field">
                    <label>{t('focus.icon')}</label>
                    <div className="mono focus-icon">{selected.icon}</div>
                  </div>
                )}

                {renderRefList(t('focus.prerequisite'), selected.prerequisite, false)}
                {renderRefList(t('focus.mutuallyExclusive'), selected.mutuallyExclusive, true)}

                {selected.completionReward && selected.completionReward.raw.length > 0 && (
                  <div className="focus-field">
                    <label>{t('focus.completionReward')}</label>
                    <div className="mono focus-raw">
                      {renderRawEntries(selected.completionReward.raw, 0)}
                    </div>
                  </div>
                )}

                {(unreachable.has(selected.id) || missingRefs(selected).length > 0) && (
                  <div className="focus-warnings">
                    {unreachable.has(selected.id) && (
                      <div className="badge warn" title={t('focus.unreachableHint', 'No path from a root focus')}>
                        {t('focus.unreachable', 'Unreachable')}
                      </div>
                    )}
                    {missingRefs(selected).length > 0 && (
                      <div className="badge warn" title={missingRefs(selected).join(', ')}>
                        {t('focus.missingRefs', 'Broken refs')}: {missingRefs(selected).join(', ')}
                      </div>
                    )}
                  </div>
                )}

                {mode === 'view' && (
                  <button
                    className="btn small"
                    onClick={() => {
                      const next = !viewCodeOpen
                      setViewCodeOpen(next)
                      if (next && selected && !codeLoaded) void loadBlock(selected.id)
                    }}
                  >
                    {viewCodeOpen
                      ? t('focus.hideCode', 'Hide code')
                      : t('focus.showCode', 'Show code')}
                  </button>
                )}
              </>
            )}
          </div>
        </aside>
      )}

      {tree && !selected && !adding && (
        <div className="focus-edit-dock">
          <div className="focus-edit-dock-heading">
            <div>
              <strong>{t('focus.editingTitle', 'Focus editor')}</strong>
              <span>{mode === 'edit' ? t('focus.modeEdit', 'Edit') : t('focus.modeView', 'View')}</span>
            </div>
            <button
              type="button"
              role="switch"
              aria-checked={mode === 'edit'}
              aria-label={t('focus.toggleEditMode', 'Toggle focus editing')}
              className={`focus-edit-switch ${mode === 'edit' ? 'active' : ''}`}
              onClick={toggleEditMode}
            >
              <span />
            </button>
          </div>
          {mode === 'edit' && (
            <div className="focus-edit-dock-actions">
              <button className="btn small primary" onClick={startAdd} disabled={adding}>
                {t('focus.addFocus', 'Add focus')}
              </button>
            </div>
          )}
        </div>
      )}

      {notice && (
        <div className="notice" style={{ position: 'absolute', bottom: 16, left: 80, zIndex: 20, margin: 0 }}>
          {notice}
        </div>
      )}
      {error && tree && (
        <div className="notice error" style={{ position: 'absolute', bottom: 16, left: 80, zIndex: 20, margin: 0 }}>
          {error}
        </div>
      )}

      <nav className="focus-rail">
        <button className="rail-btn" title={t('focus.exit')} onClick={onExit}>
          <CloseIcon size={18} />
        </button>
      </nav>

      {loading && (
        <div className="focus-overlay">
          <div className="focus-overlay-card">
            <div className="spinner" />
            <span>{t('focus.loading')}</span>
          </div>
        </div>
      )}

      {!loading && error && !tree && (
        <div className="focus-overlay">
          <div className="focus-overlay-card error">
            <h2>{t('focus.loadFailed')}</h2>
            <p className="muted small">{error}</p>
            <div className="row">
              <button className="btn small" onClick={onExit}>{t('focus.exit')}</button>
            </div>
          </div>
        </div>
      )}
    </div>
  )
}

function renderRawEntries(entries: RawEntry[], depth: number): React.ReactNode {
  if (depth > 4) return null
  const indent = '\t'.repeat(depth)
  return entries.map((e, i) => {
    const prefix = `${indent}${e.key ?? ''}${e.op ? ` ${e.op} ` : ' = '}`
    if (typeof e.value === 'string') {
      return <div key={i}>{prefix}{e.value}</div>
    }
    return (
      <div key={i}>
        {prefix}
        {renderRawEntries(e.value as RawEntry[], depth + 1)}
      </div>
    )
  })
}

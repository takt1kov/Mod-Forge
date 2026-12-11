import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { listFocusFiles, readFocusFile } from '../../api'
import type { FocusTree, Focus, RawEntry } from '../../types'
import { CloseIcon, FitIcon, MinusIcon, PlusIcon, MaximizeIcon, MinimizeIcon } from '../map/Icons'

const NODE_W = 160
const NODE_H = 56
const GAP_X = 220
const GAP_Y = 90
const MIN_PANEL_W = 280
const MAX_PANEL_W = 900
const DEFAULT_PANEL_W = 380

type Props = {
  projectRoot: string
  onClose: () => void
}

export default function FocusPanel({ projectRoot, onClose }: Props) {
  const { t } = useTranslation()
  const [tree, setTree] = useState<FocusTree | null>(null)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const [view, setView] = useState({ scale: 1, x: 0, y: 0 })
  const [dragging, setDragging] = useState(false)
  const [dragStart, setDragStart] = useState({ x: 0, y: 0, vx: 0, vy: 0 })
  const [panelWidth, setPanelWidth] = useState(DEFAULT_PANEL_W)
  const [resizing, setResizing] = useState(false)
  const resStartRef = useRef({ x: 0, width: DEFAULT_PANEL_W })
  const [maximized, setMaximized] = useState(false)
  const panelRef = useRef<HTMLDivElement>(null)

  useEffect(() => {
    ;(async () => {
      setLoading(true)
      setError(null)
      try {
        const files = await listFocusFiles(projectRoot)
        if (files.length === 0) {
          setError('No focus files found')
          setLoading(false)
          return
        }
        const data = await readFocusFile(projectRoot, files[0])
        setTree(data)
      } catch (cause) {
        setError(String(cause))
      } finally {
        setLoading(false)
      }
    })()
  }, [projectRoot])

  const byId = useMemo(() => {
    const map = new Map<string, Focus>()
    tree?.focuses.forEach((f) => map.set(f.id, f))
    return map
  }, [tree])

  const graphBounds = useMemo(() => {
    if (!tree) return { minX: 0, minY: 0, maxX: 0, maxY: 0 }
    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity
    for (const f of tree.focuses) {
      const x = f.x * GAP_X
      const y = f.y * GAP_Y
      minX = Math.min(minX, x)
      minY = Math.min(minY, y)
      maxX = Math.max(maxX, x + NODE_W)
      maxY = Math.max(maxY, y + NODE_H)
    }
    return { minX, minY, maxX, maxY }
  }, [tree])

  const fit = useCallback(() => {
    const b = graphBounds
    setView({
      scale: 1,
      x: -(b.minX * 1 + 40),
      y: -(b.minY * 1 + 40),
    })
  }, [graphBounds])

  useEffect(() => {
    if (tree) {
      const raf = requestAnimationFrame(fit)
      return () => cancelAnimationFrame(raf)
    }
  }, [tree, fit])

  function toggleMaximize() {
    setMaximized((m) => !m)
  }

  function handleResizePointerDown(e: React.PointerEvent) {
    e.stopPropagation()
    e.currentTarget.setPointerCapture(e.pointerId)
    setResizing(true)
    resStartRef.current = { x: e.clientX, width: maximized ? 0 : panelWidth }
  }

  function handleResizePointerMove(e: React.PointerEvent) {
    if (!resizing) return
    const dx = e.clientX - resStartRef.current.x
    const newWidth = Math.max(MIN_PANEL_W, Math.min(MAX_PANEL_W, resStartRef.current.width + dx))
    setPanelWidth(newWidth)
  }

  function handleResizePointerUp(e: React.PointerEvent) {
    e.currentTarget.releasePointerCapture(e.pointerId)
    setResizing(false)
  }

  function zoomBy(factor: number) {
    setView((v) => ({ ...v, scale: Math.max(0.2, Math.min(3, v.scale * factor)) }))
  }

  function handlePointerDown(e: React.PointerEvent) {
    if (e.button !== 0) return
    setDragging(true)
    setDragStart({ x: e.clientX, y: e.clientY, vx: view.x, vy: view.y })
  }

  function handlePointerMove(e: React.PointerEvent) {
    if (!dragging) return
    setView((v) => ({ ...v, x: dragStart.vx + (e.clientX - dragStart.x), y: dragStart.vy + (e.clientY - dragStart.y) }))
  }

  function handlePointerUp() {
    setDragging(false)
  }

  const selected = selectedId ? byId.get(selectedId) ?? null : null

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

  return (
    <aside
      ref={panelRef}
      className={`focus-panel ${maximized ? 'maximized' : ''} ${resizing ? 'resizing' : ''}`}
      style={{ width: maximized ? '100%' : panelWidth }}
      onPointerMove={handleResizePointerMove}
      onPointerUp={handleResizePointerUp}
    >
      <header className="focus-panel-head">
        <div>
          <h2>{t('modules.focus.title')}</h2>
          <div className="focus-panel-sub">
            <span className="mono">{tree?.filePath ?? t('focus.loading')}</span>
            {tree && (
              <span className="focus-count">{t('focus.focusCount', { n: tree.focuses.length })}</span>
            )}
          </div>
        </div>
        <div className="focus-panel-actions">
          <button className="icon-btn" onClick={toggleMaximize} title={maximized ? t('focus.restore') : t('focus.maximize')}>
            {maximized ? <MinimizeIcon size={16} /> : <MaximizeIcon size={16} />}
          </button>
          <button className="icon-btn" onClick={onClose} title={t('focus.exit')}>
            <CloseIcon size={16} />
          </button>
        </div>
      </header>

      <div className="focus-resize-handle" onPointerDown={handleResizePointerDown}>
        <div className="resize-line" />
      </div>

      {tree && (
        <div
          className="focus-viewport"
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
              {tree.focuses.map((f) => {
                const prerequisites = f.prerequisite.map((pid) => byId.get(pid)).filter(Boolean) as Focus[]
                return (
                  <g key={f.id}>
                    {prerequisites.map((p) => renderEdge(p, f))}
                  </g>
                )
              })}
              {tree.focuses.map((f) => {
                const isSelected = f.id === selectedId
                return (
                  <g
                    key={f.id}
                    className={`focus-node ${isSelected ? 'selected' : ''}`}
                    onClick={(e) => { e.stopPropagation(); setSelectedId(f.id) }}
                    style={{ cursor: 'pointer' }}
                    transform={`translate(${f.x * GAP_X},${f.y * GAP_Y})`}
                  >
                    <rect
                      width={NODE_W}
                      height={NODE_H}
                      rx={8}
                      fill={isSelected ? '#2d3748' : '#1a202c'}
                      stroke={isSelected ? '#e05a56' : '#4a5568'}
                      strokeWidth={isSelected ? 2 : 1}
                    />
                    <text x={NODE_W / 2} y={20} textAnchor="middle" fill="#e7eaf0" fontSize={11} fontWeight={600}>
                      {f.id.replace(/^DEM_/, '')}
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

      {selected && (
        <div className="focus-details">
          <h3>{selected.id.replace(/^DEM_/, '')}</h3>

          {selected.icon && (
            <div className="focus-field">
              <label>{t('focus.icon')}</label>
              <div className="mono focus-icon">{selected.icon}</div>
            </div>
          )}

          {selected.prerequisite.length > 0 && (
            <div className="focus-field">
              <label>{t('focus.prerequisite')}</label>
              <ul className="focus-list">
                {selected.prerequisite.map((pid) => {
                  const p = byId.get(pid)
                  return p ? (
                    <li key={pid} className="focus-list-item">
                      <button onClick={() => setSelectedId(pid)}>{p.id.replace(/^DEM_/, '')}</button>
                    </li>
                  ) : (
                    <li key={pid} className="focus-list-item muted">{pid}</li>
                  )
                })}
              </ul>
            </div>
          )}

          {selected.mutuallyExclusive.length > 0 && (
            <div className="focus-field">
              <label>{t('focus.mutuallyExclusive')}</label>
              <ul className="focus-list">
                {selected.mutuallyExclusive.map((mid) => {
                  const m = byId.get(mid)
                  return m ? (
                    <li key={mid} className="focus-list-item">
                      <button onClick={() => setSelectedId(mid)}>{m.id.replace(/^DEM_/, '')}</button>
                    </li>
                  ) : (
                    <li key={mid} className="focus-list-item muted">{mid}</li>
                  )
                })}
              </ul>
            </div>
          )}

          {selected.completionReward && (
            <div className="focus-field">
              <label>{t('focus.completionReward')}</label>
              <div className="mono focus-raw">
                {renderRawEntries(selected.completionReward.raw, 0)}
              </div>
            </div>
          )}
        </div>
      )}

      {loading && (
        <div className="focus-overlay">
          <div className="focus-overlay-card">
            <div className="spinner" />
            <span>{t('focus.loading')}</span>
          </div>
        </div>
      )}

      {!loading && error && (
        <div className="focus-overlay">
          <div className="focus-overlay-card error">
            <h2>{t('focus.loadFailed')}</h2>
            <p className="muted small">{error}</p>
          </div>
        </div>
      )}
    </aside>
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

import { useEffect, useMemo, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { listFocusFiles, listFocusTags, readFocusFile } from '../../api'
import type { FocusTree, Focus } from '../../types'
import { CloseIcon, MinusIcon, PlusIcon } from './Icons'

const NODE_W = 160
const NODE_H = 56
const GAP_X = 220
const GAP_Y = 90

type Props = {
  root: string
  onExit: () => void
}

export default function FocusWorkspace({ root, onExit }: Props) {
  const { t } = useTranslation()
  const [tree, setTree] = useState<FocusTree | null>(null)
  const [loading, setLoading] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [selectedId, setSelectedId] = useState<string | null>(null)
  const [view, setView] = useState({ scale: 1, x: 0, y: 0 })
  const [rightDrag, setRightDrag] = useState(false)
  const [rightDragStart, setRightDragStart] = useState({ x: 0, y: 0, vx: 0, vy: 0 })
  const [tags, setTags] = useState<string[]>([])
  const [selectedTag, setSelectedTag] = useState('')
  const [tagInput, setTagInput] = useState('')
  const tagInputRef = useRef<HTMLInputElement>(null)
  const svgRef = useRef<SVGSVGElement>(null)

  useEffect(() => {
    ;(async () => {
      try {
        const availableTags = await listFocusTags(root)
        setTags(availableTags)
        if (availableTags.length > 0) {
          const firstTag = availableTags[0]
          setSelectedTag(firstTag)
          setTagInput(firstTag)
          await loadFocusTree(firstTag)
        }
      } catch {
        // ignore
      }
    })()
  }, [root])

  async function loadFocusTree(tag: string) {
    if (!tag) return
    setLoading(true)
    setError(null)
    try {
      const files = await listFocusFiles(root)
      if (files.length === 0) {
        setError('No focus files found')
        setLoading(false)
        return
      }
      const matchingFile = files.find(f => f.toLowerCase().includes(tag.toLowerCase()))
      const fileToLoad = matchingFile || files[0]
      const data = await readFocusFile(root, fileToLoad)
      setTree(data)
      setLoading(false)
      setTimeout(() => fitView(), 0)
    } catch (cause) {
      setError(String(cause))
      setLoading(false)
    }
  }

  useEffect(() => {
    if (selectedTag) {
      loadFocusTree(selectedTag)
    }
  }, [selectedTag])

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

  function fitView() {
    const b = graphBounds
    if (b.maxX <= 0 || b.maxY <= 0) return
    const treeW = b.maxX - b.minX
    const treeH = b.maxY - b.minY
    const padding = 100
    const availW = svgRef.current?.clientWidth || 1200
    const availH = svgRef.current?.clientHeight || 800
    const scale = Math.min(availW / (treeW + padding * 2), availH / (treeH + padding * 2), 1.5)
    const cx = (b.minX + b.maxX) / 2
    const cy = (b.minY + b.maxY) / 2
    setView({ scale, x: -cx * scale, y: -cy * scale })
  }

  function zoomBy(factor: number) {
    setView((v) => ({ ...v, scale: Math.max(0.2, Math.min(3, v.scale * factor)) }))
  }

  function handleWheel(e: React.WheelEvent) {
    e.preventDefault()
    const factor = e.deltaY < 0 ? 1.1 : 1 / 1.1
    zoomBy(factor)
  }

  function handlePointerDown(e: React.PointerEvent) {
    if (e.button === 2) {
      e.preventDefault()
      setRightDrag(true)
      setRightDragStart({ x: e.clientX, y: e.clientY, vx: view.x, vy: view.y })
    }
  }

  function handlePointerMove(e: React.PointerEvent) {
    if (!rightDrag) return
    setView((v) => ({ ...v, x: rightDragStart.vx + (e.clientX - rightDragStart.x), y: rightDragStart.vy + (e.clientY - rightDragStart.y) }))
  }

  function handlePointerUp() {
    setRightDrag(false)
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
    <div className="focus-workspace">
      <div className="focus-topbar">
        <div className="focus-brand">
          <div className="brand-mark">MF</div>
          <div>
            <div className="brand-name">{t('modules.focus.title')}</div>
            <div className="brand-sub">{tree?.filePath ?? t('focus.loading')}</div>
          </div>
        </div>
        <div className="focus-topbar-right">
          {tree && (
            <span className="focus-count">{t('focus.focusCount', { n: tree.focuses.length })}</span>
          )}
        </div>
      </div>

      {tree && (
        <div
          className="focus-viewport"
          onWheel={handleWheel}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerLeave={handlePointerUp}
          style={{ cursor: rightDrag ? 'grabbing' : 'grab' }}
        >
          <svg className="focus-svg" ref={svgRef}>
            <defs>
              <marker id="arrowhead" markerWidth="10" markerHeight="7" refX="10" refY="3.5" orient="auto">
                <polygon points="0 0, 10 3.5, 0 7" fill="#4a5568" />
              </marker>
              <pattern id="grid" width="40" height="40" patternUnits="userSpaceOnUse">
                <path d="M 40 0 L 0 0 0 40" fill="none" stroke="rgba(255,255,255,0.04)" strokeWidth="1"/>
              </pattern>
            </defs>
            <rect width="100%" height="100%" fill="url(#grid)" />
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
                    {f.icon && (
                      <image
                        href={f.icon}
                        x={4}
                        y={4}
                        width={16}
                        height={16}
                        preserveAspectRatio="xMidYMid meet"
                      />
                    )}
                    <rect
                      width={NODE_W}
                      height={NODE_H}
                      rx={8}
                      fill={isSelected ? '#2d3748' : '#1a202c'}
                      stroke={isSelected ? '#e05a56' : '#4a5568'}
                      strokeWidth={isSelected ? 2 : 1}
                    />
                    <text x={f.icon ? 24 : NODE_W / 2} y={20} textAnchor={f.icon ? 'start' : 'middle'} fill="#e7eaf0" fontSize={11} fontWeight={600}>
                      {f.id}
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
          </div>
        </div>
      )}

      {selected && (
        <aside className="focus-panel">
          <header className="focus-panel-head">
            <div>
              <h2>{selected.id}</h2>
              <div className="focus-panel-sub">
                <span className="mono">{t('focus.cost', { n: selected.cost })}</span>
                {selected.mutuallyExclusive.length > 0 && (
                  <span className="badge warn">{t('focus.mutuallyExclusive')}</span>
                )}
              </div>
            </div>
            <button className="icon-btn" onClick={() => setSelectedId(null)}>
              <CloseIcon size={16} />
            </button>
          </header>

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
                      <button onClick={() => setSelectedId(pid)}>{p.id}</button>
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
                      <button onClick={() => setSelectedId(mid)}>{m.id}</button>
                    </li>
                  ) : (
                    <li key={mid} className="focus-list-item muted">{mid}</li>
                  )
                })}
              </ul>
            </div>
          )}
        </aside>
      )}

      <nav className="focus-rail">
        <button className="rail-btn" title={t('focus.exit')} onClick={onExit}>
          <CloseIcon size={18} />
        </button>
      </nav>

      <div className="focus-tag-selector">
        <label className="focus-tag-label">{t('focus.countryTag')}</label>
        <select
          className="focus-tag-select"
          value={tagInput}
          onChange={(e) => {
            const val = e.target.value
            setTagInput(val)
            setSelectedTag(val)
          }}
        >
          {tags.map((tag) => (
            <option key={tag} value={tag}>{tag}</option>
          ))}
        </select>
        <input
          ref={tagInputRef}
          type="text"
          className="focus-tag-input"
          placeholder="GEN"
          value={tagInput}
          onChange={(e) => {
            const val = e.target.value.toUpperCase()
            setTagInput(val)
            setSelectedTag(val)
          }}
        />
      </div>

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
            <div className="row">
              <button className="btn small" onClick={onExit}>{t('focus.exit')}</button>
            </div>
          </div>
        </div>
      )}
    </div>
  )
}

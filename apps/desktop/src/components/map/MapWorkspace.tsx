import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { detectBaseGame, openMap, pickProjectTextFile, renderMap, renderProvinceIds, saveStates } from '../../api'
import type { Settings } from '../../storage'
import type { MapMeta, MapMode, MapState, ProjectInfo, StateEdit, StateDraft } from '../../types'
import MapViewport from './MapViewport'
import StatePanel from './StatePanel'
import FocusWorkspace from '../focus/FocusWorkspace'
import CountryWorkspace from '../country/CountryWorkspace'
import WorkspaceFileEditor from './WorkspaceFileEditor'
import {
  CloseIcon,
  ExitIcon,
  GearIcon,
  InfoIcon,
  LoadIcon,
  SaveIcon,
  FocusIcon,
  CountryIcon,
  LocIcon,
} from './Icons'

type Props = {
  project: ProjectInfo
  settings: Settings
  onSettingsChange: (patch: Partial<Settings>) => void
  onExit: () => void
}

type Notice = { kind: 'ok' | 'error' | 'warn'; text: string }
type Workspace = 'map' | 'focus' | 'countries' | 'file'
type FileWorkspaceTab = { path: string; dirty: boolean }

const modes: MapMode[] = ['political', 'states', 'terrain']
const EMPTY_DEPENDENCIES: string[] = []

function draftFromState(state: MapState): StateDraft {
  return {
    owner: state.owner ?? '',
    controller: state.controller ?? '',
    manpower: String(state.manpower),
    category: state.category ?? '',
    buildings: state.buildings.map((b) => ({ name: b.name, level: b.level, province: null })),
    victoryPoints: state.victoryPoints.map((vp) => ({ province: vp.province, points: vp.points })),
    resources: state.resources.map((r) => ({ name: r.name, amount: r.amount })),
    cores: [...state.cores],
  }
}

function isDirty(state: MapState, draft: StateDraft | undefined): boolean {
  if (!draft) return false
  const manpower = draft.manpower.trim() === '' ? state.manpower : Number(draft.manpower)
  if (
    draft.owner.trim().toUpperCase() !== (state.owner ?? '').toUpperCase() ||
    draft.controller.trim().toUpperCase() !== (state.controller ?? '').toUpperCase() ||
    (Number.isFinite(manpower) ? manpower : state.manpower) !== state.manpower ||
    draft.category.trim() !== (state.category ?? '')
  ) {
    return true
  }
  // Buildings
  if (buildingsDiffer(state.buildings, draft.buildings)) return true
  // Victory points
  if (victoryPointsDiffer(state.victoryPoints, draft.victoryPoints)) return true
  // Resources
  if (resourcesDiffer(state.resources, draft.resources)) return true
  // Cores
  if (coresDiffer(state.cores, draft.cores)) return true
  return false
}

function buildingsDiffer(a: { name: string; level: number }[], b: { name: string; level: number; province?: number | null }[]): boolean {
  if (a.length !== b.length) return true
  const keyOf = (bld: { name: string; level: number; province?: number | null }) =>
    bld.province != null ? `${bld.province}:${bld.name}` : bld.name
  const mapA = new Map(a.map((x) => [keyOf(x), x.level]))
  for (const x of b) {
    if (mapA.get(keyOf(x)) !== x.level) return true
  }
  return false
}

function victoryPointsDiffer(a: { province: number; points: number }[], b: { province: number; points: number }[]): boolean {
  if (a.length !== b.length) return true
  const mapA = new Map(a.map((x) => [x.province, x.points]))
  for (const x of b) {
    if (mapA.get(x.province) !== x.points) return true
  }
  return false
}

function resourcesDiffer(a: { name: string; amount: number }[], b: { name: string; amount: number }[]): boolean {
  if (a.length !== b.length) return true
  const mapA = new Map(a.map((x) => [x.name, x.amount]))
  for (const x of b) {
    if (mapA.get(x.name) !== x.amount) return true
  }
  return false
}

function coresDiffer(a: string[], b: string[]): boolean {
  if (a.length !== b.length) return true
  const setA = new Set(a.map((c) => c.toUpperCase()))
  for (const c of b) {
    if (!setA.has(c.toUpperCase())) return true
  }
  return false
}

export default function MapWorkspace({ project, settings, onSettingsChange, onExit }: Props) {
  const { t } = useTranslation()
  const baseGame = useMemo(
    () => project.baseGame || settings.baseGamePath || null,
    [project.baseGame, settings.baseGamePath],
  )
  const dependencyRoots = project.dependencyRoots ?? EMPTY_DEPENDENCIES

  const [meta, setMeta] = useState<MapMeta | null>(null)
  const [loading, setLoading] = useState(true)
  const [loadError, setLoadError] = useState<string | null>(null)
  const [mode, setMode] = useState<MapMode>('political')
  const [imageUrl, setImageUrl] = useState<string | null>(null)
  const [idsUrl, setIdsUrl] = useState<string | null>(null)
  const [rendering, setRendering] = useState(false)
  const [selectedId, setSelectedId] = useState<number | null>(null)
  const [drafts, setDrafts] = useState<Record<number, StateDraft>>({})
  const [saving, setSaving] = useState(false)
  const [notice, setNotice] = useState<Notice | null>(null)
  const [modal, setModal] = useState<'settings' | 'overview' | null>(null)
  const [confirmLoad, setConfirmLoad] = useState(false)
  const [revision, setRevision] = useState(0)
  const [detecting, setDetecting] = useState(false)
  const [activeWorkspace, setActiveWorkspace] = useState<Workspace>('map')
  const storageKey = `modforge-file-workspaces:${encodeURIComponent(project.root.toLowerCase())}`
  const [fileTabs, setFileTabs] = useState<FileWorkspaceTab[]>(() => {
    try {
      const stored = JSON.parse(localStorage.getItem(storageKey) ?? '[]')
      return Array.isArray(stored) ? stored.filter((path): path is string => typeof path === 'string').map((path) => ({ path, dirty: false })) : []
    } catch { return [] }
  })
  const [activeFilePath, setActiveFilePath] = useState<string | null>(null)
  const previousStorageKey = useRef(storageKey)

  useEffect(() => {
    if (previousStorageKey.current !== storageKey) {
      previousStorageKey.current = storageKey
      try {
        const stored = JSON.parse(localStorage.getItem(storageKey) ?? '[]')
        setFileTabs(Array.isArray(stored) ? stored.filter((path): path is string => typeof path === 'string').map((path) => ({ path, dirty: false })) : [])
      } catch { setFileTabs([]) }
      setActiveFilePath(null)
      setActiveWorkspace('map')
      return
    }
    localStorage.setItem(storageKey, JSON.stringify(fileTabs.map(({ path }) => path)))
  }, [storageKey, fileTabs])

  async function addFileWorkspace() {
    try {
      const path = await pickProjectTextFile(project.root)
      if (!path) return
      const existing = fileTabs.find((tab) => tab.path.toLowerCase() === path.toLowerCase())
      if (existing) setActiveFilePath(existing.path)
      else { setFileTabs((tabs) => [...tabs, { path, dirty: false }]); setActiveFilePath(path) }
      setActiveWorkspace('file')
    } catch (cause) { setNotice({ kind: 'error', text: String(cause) }) }
  }

  function closeFileWorkspace(path: string) {
    const tab = fileTabs.find((item) => item.path === path)
    const hasDraft = localStorage.getItem(`modforge-file-draft:${encodeURIComponent(project.root.toLowerCase())}:${path}`) !== null
    const message = tab?.dirty || hasDraft ? t('workspaceFiles.closeDirtyConfirm', { path }) : t('workspaceFiles.closeConfirm', { path })
    if (!window.confirm(message)) return
    localStorage.removeItem(`modforge-file-draft:${encodeURIComponent(project.root.toLowerCase())}:${path}`)
    const remaining = fileTabs.filter((item) => item.path !== path)
    setFileTabs(remaining)
    if (activeFilePath === path) {
      setActiveFilePath(remaining[0]?.path ?? null)
      if (!remaining.length) setActiveWorkspace('map')
    }
  }

  const pngCache = useRef<Record<string, string>>({})
  const idsRef = useRef<string | null>(null)

  const clearPngCache = useCallback(() => {
    for (const url of Object.values(pngCache.current)) URL.revokeObjectURL(url)
    pngCache.current = {}
    if (idsRef.current) URL.revokeObjectURL(idsRef.current)
    idsRef.current = null
  }, [])

  useEffect(() => clearPngCache, [clearPngCache])

  const loadMap = useCallback(async () => {
    setLoading(true)
    setLoadError(null)
    setImageUrl(null)
    setIdsUrl(null)
    setSelectedId(null)
    setDrafts({})
    clearPngCache()
    try {
      const data = await openMap(project.root, baseGame, dependencyRoots)
      setMeta(data)
    } catch (cause) {
      setMeta(null)
      setLoadError(String(cause))
    } finally {
      setLoading(false)
    }
  }, [project.root, baseGame, dependencyRoots, clearPngCache])

  useEffect(() => {
    void loadMap()
  }, [loadMap])

  useEffect(() => {
    if (!meta) return
    let cancelled = false
    setRendering(true)
    void (async () => {
      try {
        let url = pngCache.current[mode]
        if (!url) {
          const buffer = await renderMap(mode)
          if (cancelled) return
          url = URL.createObjectURL(new Blob([buffer], { type: 'image/png' }))
          pngCache.current[mode] = url
        }
        if (!cancelled) setImageUrl(url)
      } catch (cause) {
        if (!cancelled) {
          setNotice({ kind: 'error', text: t('map.renderError', { msg: String(cause) }) })
        }
      } finally {
        if (!cancelled) setRendering(false)
      }
    })()
    return () => {
      cancelled = true
    }
  }, [meta, mode, revision, t])

  useEffect(() => {
    if (!meta) return
    let cancelled = false
    void (async () => {
      try {
        const buffer = await renderProvinceIds()
        if (cancelled) return
        if (!idsRef.current) {
          idsRef.current = URL.createObjectURL(new Blob([buffer], { type: 'image/png' }))
        }
        setIdsUrl(idsRef.current)
      } catch {
        // Hover stays unavailable; the map itself still works.
      }
    })()
    return () => {
      cancelled = true
    }
  }, [meta])

  useEffect(() => {
    if (!notice) return
    const timer = setTimeout(() => setNotice(null), 7000)
    return () => clearTimeout(timer)
  }, [notice])

  const stateById = useMemo(
    () => new Map((meta?.states ?? []).map((state) => [state.id, state])),
    [meta],
  )

  const dirtyIds = useMemo(() => {
    if (!meta) return [] as number[]
    return Object.keys(drafts)
      .map(Number)
      .filter((id) => {
        const state = stateById.get(id)
        return state ? isDirty(state, drafts[id]) : false
      })
  }, [drafts, stateById, meta])

  const selectedState = selectedId !== null ? stateById.get(selectedId) ?? null : null
  const selectedDraft =
    selectedState !== null
      ? drafts[selectedState.id] ?? draftFromState(selectedState)
      : null

  function updateDraft(id: number, patch: Partial<StateDraft>) {
    const state = stateById.get(id)
    if (!state) return
    setDrafts((current) => ({
      ...current,
      [id]: { ...(current[id] ?? draftFromState(state)), ...patch },
    }))
  }

  function discardDraft(id: number) {
    setDrafts((current) => {
      const next = { ...current }
      delete next[id]
      return next
    })
  }

  async function saveIds(ids: number[]) {
    if (!meta || saving) return
    const edits: StateEdit[] = []
    for (const id of ids) {
      const state = stateById.get(id)
      const draft = drafts[id]
      if (!state || !draft) continue
      const edit: StateEdit = { id }
      const owner = draft.owner.trim().toUpperCase()
      if (owner !== (state.owner ?? '')) edit.owner = owner
      const controller = draft.controller.trim().toUpperCase()
      if (controller !== (state.controller ?? '')) edit.controller = controller
      const parsed = draft.manpower.trim() === '' ? state.manpower : Number(draft.manpower)
      const manpower = Number.isFinite(parsed) ? Math.max(0, Math.round(parsed)) : state.manpower
      if (manpower !== state.manpower) edit.manpower = manpower
      const category = draft.category.trim()
      if (category !== (state.category ?? '')) edit.category = category
      // Buildings
      if (buildingsDiffer(state.buildings, draft.buildings)) {
        edit.buildings = draft.buildings.filter((b) => b.level > 0)
      }
      // Victory points
      if (victoryPointsDiffer(state.victoryPoints, draft.victoryPoints)) {
        edit.victoryPoints = draft.victoryPoints.filter((vp) => vp.points > 0)
      }
      // Resources
      if (resourcesDiffer(state.resources, draft.resources)) {
        edit.resources = draft.resources.filter((r) => r.amount > 0)
      }
      // Cores
      if (coresDiffer(state.cores, draft.cores)) {
        edit.cores = draft.cores.map((c) => c.trim().toUpperCase()).filter(Boolean)
      }
      if (Object.keys(edit).length > 1) edits.push(edit)
    }
    if (edits.length === 0) {
      setNotice({ kind: 'warn', text: t('map.noChanges') })
      return
    }
    setSaving(true)
    try {
      const result = await saveStates(project.root, baseGame, edits, dependencyRoots)
      setMeta(result.meta)
      setDrafts((current) => {
        const next = { ...current }
        for (const edit of edits) delete next[edit.id]
        return next
      })
      if (result.report.savedFiles.length === 0) {
        setNotice({ kind: 'warn', text: t('map.noChanges') })
      } else {
        setNotice({
          kind: 'ok',
          text: t('map.saved', {
            files: result.report.savedFiles.length,
            backups: result.report.backups.length,
          }),
        })
      }
      const cached = pngCache.current.political
      if (cached) {
        URL.revokeObjectURL(cached)
        delete pngCache.current.political
      }
      setRevision((value) => value + 1)
    } catch (cause) {
      setNotice({ kind: 'error', text: t('map.saveError', { msg: String(cause) }) })
    } finally {
      setSaving(false)
    }
  }

  function confirmReload() {
    setConfirmLoad(false)
    void loadMap().then(() => setRevision((value) => value + 1))
  }

  async function autodetect() {
    setDetecting(true)
    try {
      const path = await detectBaseGame()
      if (path) onSettingsChange({ baseGamePath: path })
    } finally {
      setDetecting(false)
    }
  }

  return (
    <div
      className="map-workspace"
      onContextMenu={(e) => e.preventDefault()}
    >
      {/* Workspace tabs */}
      <div className="workspace-tabs">
        <div className="workspace-tab-list">
        <button
          className={`workspace-tab ${activeWorkspace === 'map' ? 'active' : ''}`}
          onClick={() => setActiveWorkspace('map')}
        >
          <LocIcon size={14} />
          <span>{t('map.title')}</span>
        </button>
        <button
          className={`workspace-tab ${activeWorkspace === 'focus' ? 'active' : ''}`}
          onClick={() => setActiveWorkspace('focus')}
        >
          <FocusIcon size={14} />
          <span>{t('modules.focus.title')}</span>
        </button>
        <button
          className={`workspace-tab ${activeWorkspace === 'countries' ? 'active' : ''}`}
          onClick={() => setActiveWorkspace('countries')}
        >
          <CountryIcon size={14} />
          <span>{t('modules.countries.title')}</span>
        </button>
        {fileTabs.map(({ path, dirty }) => (
          <div className={`workspace-file-tab ${activeWorkspace === 'file' && activeFilePath === path ? 'active' : ''}`} key={path} title={path}>
            <button className="workspace-file-select" onClick={() => { setActiveFilePath(path); setActiveWorkspace('file') }}>
              <span>{path.split(/[\\/]/).pop()}</span>{dirty && <i className="workspace-dirty-dot" />}
            </button>
            <button className="workspace-file-close" aria-label={t('workspaceFiles.close')} title={t('workspaceFiles.close')} onClick={() => closeFileWorkspace(path)}>×</button>
          </div>
        ))}
        </div>
        <button className="workspace-add-file" title={t('workspaceFiles.add')} aria-label={t('workspaceFiles.add')} onClick={() => void addFileWorkspace()}>+</button>
      </div>

      {activeWorkspace === 'map' && (
        <>
          {meta && (
            <MapViewport
              meta={meta}
              imageUrl={imageUrl}
              idsUrl={idsUrl}
              selectedState={selectedState}
              onSelect={(id) => setSelectedId(id)}
            />
          )}

          <div className="map-topbar">
            <div className="map-brand">
              <div className="brand-mark">MF</div>
              <div>
                <div className="brand-name">{project.name}</div>
                <div className="brand-sub">
                  {meta
                    ? t(`map.source.${meta.mapSource}`)
                    : t('map.loadingShort')}
                </div>
              </div>
            </div>
            <div className="segmented map-modes">
              {modes.map((item) => (
                <button
                  key={item}
                  className={mode === item ? 'active' : ''}
                  onClick={() => setMode(item)}
                >
                  {t(`map.modes.${item}`)}
                </button>
              ))}
            </div>
            <div className="map-topbar-right">
              {dirtyIds.length > 0 && (
                <span className="dirty-chip">{t('map.dirtyCount', { n: dirtyIds.length })}</span>
              )}
              {rendering && <span className="muted small">{t('map.rendering')}</span>}
            </div>
          </div>

          <nav className="map-rail">
            <button
              className="rail-btn"
              title={t('map.settings')}
              onClick={() => setModal('settings')}
            >
              <GearIcon />
            </button>
            <button
              className="rail-btn"
              title={t('map.overview')}
              onClick={() => setModal('overview')}
            >
              <InfoIcon />
            </button>
            <span className="rail-sep" />
            <button
              className="rail-btn"
              title={t('map.saveProject')}
              disabled={saving || dirtyIds.length === 0}
              onClick={() => void saveIds(dirtyIds)}
            >
              <SaveIcon />
            </button>
            <button
              className="rail-btn"
              title={t('map.loadProject')}
              onClick={() => setConfirmLoad(true)}
            >
              <LoadIcon />
            </button>
            <span className="rail-sep" />
            <button className="rail-btn exit" title={t('map.exit')} onClick={onExit}>
              <ExitIcon />
            </button>
          </nav>

          {selectedState && selectedDraft && (
            <StatePanel
              state={selectedState}
              draft={selectedDraft}
              categories={meta?.categories ?? []}
              dirty={isDirty(selectedState, selectedDraft)}
              saving={saving}
              onChange={(patch) => updateDraft(selectedState.id, patch)}
              onSave={() => void saveIds([selectedState.id])}
              onDiscard={() => discardDraft(selectedState.id)}
              onClose={() => setSelectedId(null)}
            />
          )}

          {notice && (
            <div className={`map-notice ${notice.kind}`}>
              <span>{notice.text}</span>
              <button className="notice-close" onClick={() => setNotice(null)}>
                <CloseIcon size={14} />
              </button>
            </div>
          )}

          {loading && (
            <div className="map-overlay">
              <div className="map-overlay-card">
                <div className="spinner" />
                <span>{t('map.loading')}</span>
              </div>
            </div>
          )}

          {!loading && loadError && (
            <div className="map-overlay">
              <div className="map-overlay-card error">
                <h2>{t('map.loadFailed')}</h2>
                <p className="muted small">{loadError}</p>
                <div className="row">
                  <button className="btn primary small" onClick={() => void loadMap()}>
                    {t('map.retry')}
                  </button>
                  <button className="btn small" onClick={onExit}>
                    {t('map.exit')}
                  </button>
                </div>
              </div>
            </div>
          )}

          {modal === 'settings' && (
            <div className="modal-backdrop" onClick={() => setModal(null)}>
              <div className="modal-card" onClick={(event) => event.stopPropagation()}>
                <header className="modal-head">
                  <h2>{t('settings.title')}</h2>
                  <button className="icon-btn" onClick={() => setModal(null)}>
                    <CloseIcon size={16} />
                  </button>
                </header>
                <div className="state-field">
                  <label>{t('settings.language')}</label>
                  <div className="segmented">
                    <button
                      className={settings.language === 'ru' ? 'active' : ''}
                      onClick={() => onSettingsChange({ language: 'ru' })}
                    >
                      RU
                    </button>
                    <button
                      className={settings.language === 'en' ? 'active' : ''}
                      onClick={() => onSettingsChange({ language: 'en' })}
                    >
                      EN
                    </button>
                  </div>
                </div>
                <div className="state-field">
                  <label htmlFor="map-base-game">{t('settings.baseGame')}</label>
                  <div className="row">
                    <input
                      id="map-base-game"
                      className="input mono"
                      value={settings.baseGamePath}
                      onChange={(event) => onSettingsChange({ baseGamePath: event.target.value })}
                      placeholder={t('settings.baseGameHint')}
                    />
                    <button className="btn small" onClick={() => void autodetect()} disabled={detecting}>
                      {detecting ? t('common.searching') : t('common.detect')}
                    </button>
                  </div>
                  <p className="muted small">{t('settings.baseGameHint')}</p>
                </div>
                <p className="muted small">{t('settings.autosaved')}</p>
              </div>
            </div>
          )}

          {modal === 'overview' && (
            <div className="modal-backdrop" onClick={() => setModal(null)}>
              <div className="modal-card" onClick={(event) => event.stopPropagation()}>
                <header className="modal-head">
                  <h2>{t('map.overview')}</h2>
                  <button className="icon-btn" onClick={() => setModal(null)}>
                    <CloseIcon size={16} />
                  </button>
                </header>
                <dl className="meta">
                  <div>
                    <dt>{t('project.name')}</dt>
                    <dd>{project.name}</dd>
                  </div>
                  <div>
                    <dt>{t('project.root')}</dt>
                    <dd className="mono">{project.root}</dd>
                  </div>
                  <div>
                    <dt>{t('project.baseGame')}</dt>
                    <dd className={project.baseGame ? 'ok-text' : 'warn-text'}>
                      {project.baseGame ?? t('project.baseGameMissing')}
                    </dd>
                  </div>
                  {meta && (
                    <>
                      <div>
                        <dt>{t('map.mapSize')}</dt>
                        <dd className="mono">
                          {meta.width} × {meta.height}
                        </dd>
                      </div>
                      <div>
                        <dt>{t('map.mapSource')}</dt>
                        <dd>{t(`map.source.${meta.mapSource}`)}</dd>
                      </div>
                      <div>
                        <dt>{t('map.statesTotal')}</dt>
                        <dd>{meta.states.length}</dd>
                      </div>
                    </>
                  )}
                  <div>
                    <dt>{t('project.inv.states')}</dt>
                    <dd>{t('project.inv.files', { n: project.inventory.stateFiles })}</dd>
                  </div>
                </dl>
                {project.warnings.length > 0 && (
                  <div className="warnings">
                    <h3>{t('project.warnings')}</h3>
                    <ul>
                      {project.warnings.map((warning, index) => (
                        <li key={index}>{warning}</li>
                      ))}
                    </ul>
                  </div>
                )}
              </div>
            </div>
          )}

          {confirmLoad && (
            <div className="modal-backdrop" onClick={() => setConfirmLoad(false)}>
              <div className="modal-card" onClick={(event) => event.stopPropagation()}>
                <header className="modal-head">
                  <h2>{t('map.confirmLoadTitle')}</h2>
                  <button className="icon-btn" onClick={() => setConfirmLoad(false)}>
                    <CloseIcon size={16} />
                  </button>
                </header>
                <p className="muted">{t('map.confirmLoadText')}</p>
                <div className="modal-actions">
                  <button className="btn small" onClick={() => setConfirmLoad(false)}>
                    {t('map.cancel')}
                  </button>
                  <button className="btn primary small" onClick={confirmReload}>
                    {t('map.confirmLoadYes')}
                  </button>
                </div>
              </div>
            </div>
          )}
        </>
      )}

      {activeWorkspace === 'focus' && project && (
        <FocusWorkspace
          root={project.root}
          baseGame={baseGame}
          dependencyRoots={dependencyRoots}
          onExit={() => setActiveWorkspace('map')}
        />
      )}

      {activeWorkspace === 'countries' && project && (
        <CountryWorkspace
          root={project.root}
          baseGame={baseGame}
          dependencyRoots={dependencyRoots}
          onExit={() => setActiveWorkspace('map')}
        />
      )}
      {activeWorkspace === 'file' && activeFilePath && project && (
        <WorkspaceFileEditor key={`${project.root}:${activeFilePath}`} root={project.root} baseGame={baseGame} dependencyRoots={dependencyRoots} path={activeFilePath} onDirtyChange={(dirty) => setFileTabs((tabs) => tabs.map((tab) => tab.path === activeFilePath ? { ...tab, dirty } : tab))} />
      )}
    </div>
  )
}

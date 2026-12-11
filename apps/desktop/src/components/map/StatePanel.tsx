import { useTranslation } from 'react-i18next'
import type { MapState, MapBuildingEdit, MapVictoryPointEdit, MapResourceEdit } from '../../types'
import { CloseIcon, PlusIcon, TrashIcon } from './Icons'

export type StateDraft = {
  owner: string
  controller: string
  manpower: string
  category: string
  buildings: MapBuildingEdit[]
  victoryPoints: MapVictoryPointEdit[]
  resources: MapResourceEdit[]
  cores: string[]
}

type Props = {
  state: MapState
  draft: StateDraft
  categories: string[]
  dirty: boolean
  saving: boolean
  onChange: (patch: Partial<StateDraft>) => void
  onSave: () => void
  onDiscard: () => void
  onClose: () => void
}

const COMMON_BUILDINGS = [
  'infrastructure',
  'industrial_complex',
  'arms_factory',
  'infantry_company',
  'naval_base',
  'airbase',
  'coastal_bunker',
  'bunker',
  'antiair',
  'raketramp',
  'rocket_site',
  'synthrefinery',
  'uranium_refinery',
  'civilian_factory',
]

export default function StatePanel({
  state,
  draft,
  categories,
  dirty,
  saving,
  onChange,
  onSave,
  onDiscard,
  onClose,
}: Props) {
  const { t } = useTranslation()
  const categoryOptions = [...categories]
  if (state.category && !categoryOptions.includes(state.category)) {
    categoryOptions.push(state.category)
  }
  if (draft.category && !categoryOptions.includes(draft.category)) {
    categoryOptions.push(draft.category)
  }

  function addBuilding() {
    onChange({
      buildings: [...draft.buildings, { name: '', level: 1, province: null }],
    })
  }

  function updateBuilding(index: number, patch: Partial<MapBuildingEdit>) {
    const buildings = [...draft.buildings]
    buildings[index] = { ...buildings[index], ...patch }
    onChange({ buildings })
  }

  function removeBuilding(index: number) {
    onChange({ buildings: draft.buildings.filter((_, i) => i !== index) })
  }

  function addVictoryPoint() {
    onChange({
      victoryPoints: [...draft.victoryPoints, { province: 0, points: 1 }],
    })
  }

  function updateVP(index: number, patch: Partial<MapVictoryPointEdit>) {
    const vps = [...draft.victoryPoints]
    vps[index] = { ...vps[index], ...patch }
    onChange({ victoryPoints: vps })
  }

  function removeVP(index: number) {
    onChange({ victoryPoints: draft.victoryPoints.filter((_, i) => i !== index) })
  }

  function addResource() {
    onChange({
      resources: [...draft.resources, { name: '', amount: 1 }],
    })
  }

  function updateResource(index: number, patch: Partial<MapResourceEdit>) {
    const resources = [...draft.resources]
    resources[index] = { ...resources[index], ...patch }
    onChange({ resources })
  }

  function removeResource(index: number) {
    onChange({ resources: draft.resources.filter((_, i) => i !== index) })
  }

  function addCore() {
    onChange({ cores: [...draft.cores, ''] })
  }

  function updateCore(index: number, value: string) {
    const cores = [...draft.cores]
    cores[index] = value.toUpperCase()
    onChange({ cores })
  }

  function removeCore(index: number) {
    onChange({ cores: draft.cores.filter((_, i) => i !== index) })
  }

  return (
    <aside className="state-panel">
      <header className="state-panel-head">
        <div>
          <h2>{state.name ?? t('map.state', { id: state.id })}</h2>
          <div className="state-panel-sub">
            <span className="mono">#{state.id}</span>
            <span className={`source-badge ${state.fileSource}`}>
              {t(`files.${state.fileSource}`)}
            </span>
            <span className="muted small">
              {t('map.provincesCount', { n: state.provinces })}
            </span>
          </div>
        </div>
        <button className="icon-btn" onClick={onClose} title={t('map.close')}>
          <CloseIcon size={16} />
        </button>
      </header>

      <div className="state-field">
        <label htmlFor="state-owner">{t('map.owner')}</label>
        <input
          id="state-owner"
          className="input"
          value={draft.owner}
          maxLength={5}
          spellCheck={false}
          placeholder="GER"
          onChange={(event) => onChange({ owner: event.target.value.toUpperCase() })}
        />
      </div>

      <div className="state-field">
        <label htmlFor="state-controller">{t('map.controller')}</label>
        <input
          id="state-controller"
          className="input"
          value={draft.controller}
          maxLength={5}
          spellCheck={false}
          placeholder="GER"
          onChange={(event) => onChange({ controller: event.target.value.toUpperCase() })}
        />
      </div>

      <div className="state-field">
        <label htmlFor="state-manpower">{t('map.manpower')}</label>
        <input
          id="state-manpower"
          className="input"
          type="number"
          min={0}
          step={1000}
          value={draft.manpower}
          onChange={(event) => onChange({ manpower: event.target.value })}
        />
      </div>

      <div className="state-field">
        <label htmlFor="state-category">{t('map.category')}</label>
        <select
          id="state-category"
          className="input"
          value={draft.category}
          onChange={(event) => onChange({ category: event.target.value })}
        >
          <option value="">{t('map.categoryNone')}</option>
          {categoryOptions.map((category) => (
            <option key={category} value={category}>
              {category}
            </option>
          ))}
        </select>
      </div>

      {/* Buildings editor */}
      <section className="state-edit-section">
        <div className="section-header">
          <h3>{t('map.buildings')}</h3>
          <button className="icon-btn small" onClick={addBuilding} title={t('map.addBuilding')}>
            <PlusIcon size={14} />
          </button>
        </div>
        {draft.buildings.length === 0 && (
          <p className="muted small">{t('map.noBuildings')}</p>
        )}
        {draft.buildings.map((building, index) => (
          <div key={index} className="edit-row">
            <select
              className="input small"
              value={building.name}
              onChange={(event) => updateBuilding(index, { name: event.target.value })}
            >
              <option value="">—</option>
              {COMMON_BUILDINGS.map((b) => (
                <option key={b} value={b}>{b.replace(/_/g, ' ')}</option>
              ))}
              {building.name && !COMMON_BUILDINGS.includes(building.name) && (
                <option value={building.name}>{building.name}</option>
              )}
            </select>
            <input
              className="input small"
              type="number"
              min={0}
              max={9}
              placeholder="Lvl"
              value={building.level || ''}
              onChange={(event) => updateBuilding(index, { level: parseInt(event.target.value) || 0 })}
              style={{ width: 50 }}
            />
            {building.province != null && (
              <input
                className="input small"
                type="number"
                min={1}
                placeholder="Prov"
                value={building.province}
                onChange={(event) => updateBuilding(index, { province: parseInt(event.target.value) || null })}
                style={{ width: 55 }}
              />
            )}
            <button
              className="icon-btn small"
              onClick={() => removeBuilding(index)}
              title={t('common.remove')}
            >
              <TrashIcon size={14} />
            </button>
          </div>
        ))}
      </section>

      {/* Victory Points editor */}
      <section className="state-edit-section">
        <div className="section-header">
          <h3>{t('map.victoryPoints')}</h3>
          <button className="icon-btn small" onClick={addVictoryPoint} title={t('map.addVictoryPoint')}>
            <PlusIcon size={14} />
          </button>
        </div>
        {draft.victoryPoints.length === 0 && (
          <p className="muted small">{t('map.noVictoryPoints')}</p>
        )}
        {draft.victoryPoints.map((vp, index) => (
          <div key={index} className="edit-row">
            <input
              className="input small"
              type="number"
              min={1}
              placeholder={t('map.province', { id: '##' })}
              value={vp.province || ''}
              onChange={(event) => updateVP(index, { province: parseInt(event.target.value) || 0 })}
              style={{ width: 65 }}
            />
            <input
              className="input small"
              type="number"
              min={0}
              placeholder="Pts"
              value={vp.points || ''}
              onChange={(event) => updateVP(index, { points: parseInt(event.target.value) || 0 })}
              style={{ width: 50 }}
            />
            <button
              className="icon-btn small"
              onClick={() => removeVP(index)}
              title={t('common.remove')}
            >
              <TrashIcon size={14} />
            </button>
          </div>
        ))}
      </section>

      {/* Resources editor */}
      <section className="state-edit-section">
        <div className="section-header">
          <h3>{t('map.resources')}</h3>
          <button className="icon-btn small" onClick={addResource} title={t('map.addResource')}>
            <PlusIcon size={14} />
          </button>
        </div>
        {draft.resources.length === 0 && (
          <p className="muted small">{t('map.noResources')}</p>
        )}
        {draft.resources.map((resource, index) => (
          <div key={index} className="edit-row">
            <input
              className="input small"
              placeholder="Type (steel, oil, etc.)"
              value={resource.name}
              onChange={(event) => updateResource(index, { name: event.target.value })}
              style={{ flex: 1 }}
            />
            <input
              className="input small"
              type="number"
              min={0}
              placeholder="Amt"
              value={resource.amount || ''}
              onChange={(event) => updateResource(index, { amount: parseInt(event.target.value) || 0 })}
              style={{ width: 50 }}
            />
            <button
              className="icon-btn small"
              onClick={() => removeResource(index)}
              title={t('common.remove')}
            >
              <TrashIcon size={14} />
            </button>
          </div>
        ))}
      </section>

      {/* Cores editor */}
      <section className="state-edit-section">
        <div className="section-header">
          <h3>{t('map.cores')}</h3>
          <button className="icon-btn small" onClick={addCore} title={t('map.addCore')}>
            <PlusIcon size={14} />
          </button>
        </div>
        {draft.cores.length === 0 && (
          <p className="muted small">{t('map.noCores')}</p>
        )}
        {draft.cores.map((core, index) => (
          <div key={index} className="edit-row">
            <input
              className="input small"
              maxLength={5}
              spellCheck={false}
              placeholder="TAG"
              value={core}
              onChange={(event) => updateCore(index, event.target.value)}
              style={{ flex: 1 }}
            />
            <button
              className="icon-btn small"
              onClick={() => removeCore(index)}
              title={t('common.remove')}
            >
              <TrashIcon size={14} />
            </button>
          </div>
        ))}
      </section>

      <div className="state-file mono">{state.filePath ?? t('map.noFile')}</div>

      {state.fileSource === 'base' && (
        <div className="notice small-state-notice">{t('map.baseCopyHint')}</div>
      )}

      <footer className="state-panel-actions">
        <button className="btn small" onClick={onDiscard} disabled={!dirty || saving}>
          {t('map.discard')}
        </button>
        <button className="btn primary small" onClick={onSave} disabled={!dirty || saving}>
          {saving ? t('map.applying') : t('map.saveState')}
        </button>
      </footer>
    </aside>
  )
}

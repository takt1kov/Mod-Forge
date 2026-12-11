import { useTranslation } from 'react-i18next'
import { isTauri } from '../api'
import type { Recent } from '../storage'
import type { ProjectInfo } from '../types'
import type { ModuleId } from './Sidebar'

type Props = {
  project: ProjectInfo | null
  recents: Recent[]
  busy: boolean
  error: string | null
  onOpen: () => void
  onOpenRecent: (root: string) => void
  onGo: (id: ModuleId) => void
}

export default function ProjectPanel({
  project,
  recents,
  busy,
  error,
  onOpen,
  onOpenRecent,
  onGo,
}: Props) {
  const { t } = useTranslation()

  if (!project) {
    return (
      <section className="panel hero">
        <div className="hero-text">
          <h1>{t('project.title')}</h1>
          <p className="muted">{t('project.empty')}</p>
          <div className="hero-actions">
            <button className="btn primary" onClick={onOpen} disabled={busy}>
              {busy ? t('common.searching') : t('project.open')}
            </button>
            <span className="muted small">{t('project.browseHint')}</span>
          </div>
          {!isTauri && <div className="notice">{t('project.demoNotice')}</div>}
          {error && <div className="notice error">{error}</div>}

          {recents.length > 0 && (
            <div className="recent">
              <h2>{t('project.recent')}</h2>
              {recents.map((item) => (
                <button
                  key={item.root}
                  className="recent-item"
                  title={item.root}
                  onClick={() => onOpenRecent(item.root)}
                >
                  <span className="recent-name">{item.name}</span>
                  <span className="recent-path mono">{item.root}</span>
                </button>
              ))}
            </div>
          )}
        </div>
      </section>
    )
  }

  const inv = project.inventory
  const cards: Array<{ id: ModuleId; enabled: boolean }> = [
    {
      id: 'map',
      enabled: inv.provincesBmp || inv.definitionCsv || Boolean(project.baseGame),
    },
    { id: 'focus', enabled: inv.focusFiles.length > 0 },
  ]

  return (
    <section className="panel">
      <header className="panel-head">
        <div>
          <h1>{project.name}</h1>
          <p className="muted small mono">{project.root}</p>
        </div>
        <button className="btn" onClick={onOpen} disabled={busy}>
          {busy ? t('common.searching') : t('project.reopen')}
        </button>
      </header>

      {error && <div className="notice error">{error}</div>}

      <div className="grid two">
        <div className="card">
          <h3>{t('project.info')}</h3>
          <dl className="meta">
            <div>
              <dt>{t('project.name')}</dt>
              <dd>{project.name}</dd>
            </div>
            <div>
              <dt>{t('project.version')}</dt>
              <dd>{project.descriptor?.supportedVersion ?? t('common.none')}</dd>
            </div>
            <div>
              <dt>{t('project.tags')}</dt>
              <dd>{project.descriptor?.tags.join(', ') || t('common.none')}</dd>
            </div>
            <div>
              <dt>{t('project.dependencies')}</dt>
              <dd>{project.descriptor?.dependencies.join(', ') || t('common.none')}</dd>
            </div>
            <div>
              <dt>{t('project.baseGame')}</dt>
              <dd className={project.baseGame ? 'ok-text' : 'warn-text'}>
                {project.baseGame ?? t('project.baseGameMissing')}
              </dd>
            </div>
          </dl>
        </div>

        <div className="card">
          <h3>{t('project.inventory')}</h3>
          <ul className="inv">
            <Inv ok={inv.provincesBmp} label={t('project.inv.provinces')} />
            <Inv ok={inv.definitionCsv} label={t('project.inv.definition')} />
            <Inv ok={inv.defaultMap} label={t('project.inv.defaultMap')} />
            <Inv
              ok={inv.stateFiles > 0}
              label={t('project.inv.states')}
              value={t('project.inv.files', { n: inv.stateFiles })}
            />
            <Inv
              ok={inv.focusFiles.length > 0}
              label={t('project.inv.focus')}
              value={t('project.inv.files', { n: inv.focusFiles.length })}
            />
            <Inv
              ok={inv.eventFiles.length > 0}
              label={t('project.inv.events')}
              value={t('project.inv.files', { n: inv.eventFiles.length })}
            />
            <Inv
              ok={inv.localisationFiles > 0}
              label={t('project.inv.loc')}
              value={t('project.inv.files', { n: inv.localisationFiles })}
            />
            <Inv ok={inv.hasDescriptor} label={t('project.inv.descriptor')} />
          </ul>
        </div>
      </div>

      {project.warnings.length > 0 && (
        <div className="card warnings">
          <h3>{t('project.warnings')}</h3>
          <ul>
            {project.warnings.map((warning, index) => (
              <li key={index}>{warning}</li>
            ))}
          </ul>
        </div>
      )}

      <div className="modules">
        {cards.map((card) => (
          <button
            key={card.id}
            className={`module-card ${card.enabled ? '' : 'disabled'}`}
            disabled={!card.enabled}
            onClick={() => onGo(card.id)}
          >
            <span className="module-title">{t(`modules.${card.id}.title`)}</span>
            <span className="module-desc">{t(`modules.${card.id}.desc`)}</span>
            <span className={`module-badge ${card.enabled ? 'ok' : 'muted'}`}>
              {card.enabled ? t('project.available') : t('project.noData')}
            </span>
          </button>
        ))}
      </div>
    </section>
  )
}

function Inv({ ok, label, value }: { ok: boolean; label: string; value?: string }) {
  return (
    <li>
      <span className={`dot ${ok ? 'ok' : 'missing'}`} />
      <span className="inv-label">{label}</span>
      <span className={`inv-value ${ok ? 'ok-text' : 'warn-text'}`}>
        {value ?? (ok ? '✓' : '—')}
      </span>
    </li>
  )
}

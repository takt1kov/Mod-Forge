import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { isTauri, listPlugins, openPluginsDirectory } from '../api'
import type { PluginCatalog } from '../types'

export default function PluginsPanel() {
  const { t } = useTranslation()
  const [catalog, setCatalog] = useState<PluginCatalog | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')

  async function refresh() {
    setBusy(true)
    setError('')
    try {
      setCatalog(await listPlugins())
    } catch (cause) {
      setError(String(cause))
    } finally {
      setBusy(false)
    }
  }

  useEffect(() => { void refresh() }, [])

  async function showFolder() {
    try {
      await openPluginsDirectory()
    } catch (cause) {
      setError(String(cause))
    }
  }

  return (
    <section className="panel plugin-panel">
      <div className="panel-head">
        <div>
          <h1>{t('plugins.title')}</h1>
          <p className="muted">{t('plugins.subtitle')}</p>
        </div>
        <div className="plugin-actions">
          <button className="btn" onClick={() => void refresh()} disabled={busy}>
            {busy ? t('common.searching') : t('plugins.refresh')}
          </button>
          <button className="btn primary" onClick={() => void showFolder()} disabled={!isTauri}>
            {t('plugins.openFolder')}
          </button>
        </div>
      </div>

      {error && <div className="notice error">{error}</div>}
      {!isTauri && <div className="notice">{t('plugins.desktopOnly')}</div>}

      <div className="plugin-card card">
        <div className="plugin-section-head">
          <div>
            <h2>{t('plugins.installed')}</h2>
            <p className="muted small">{t('plugins.folderHint')}</p>
          </div>
          <span className="plugin-count">{catalog?.plugins.length ?? 0}</span>
        </div>
        {catalog?.plugins.length ? (
          <div className="plugin-list">
            {catalog.plugins.map((plugin) => (
              <article className="plugin-entry" key={plugin.id}>
                <span className={`plugin-state ${plugin.enabled ? 'enabled' : ''}`} aria-hidden />
                <div className="plugin-entry-main">
                  <div className="plugin-entry-title">
                    <strong>{plugin.name}</strong>
                    <span className="muted small">v{plugin.version}</span>
                    <span className="plugin-api">API {plugin.apiVersion}</span>
                  </div>
                  <p>{plugin.description || plugin.id}</p>
                  <code>{plugin.id}</code>
                </div>
                <span className="muted small">{plugin.enabled ? t('plugins.detected') : t('plugins.disabled')}</span>
              </article>
            ))}
          </div>
        ) : <div className="plugin-empty muted">{t('plugins.empty')}</div>}
        {catalog?.issues.map((issue) => (
          <div className="plugin-issue" key={issue.folder}>
            <strong>{issue.folder}</strong><span>{issue.message}</span>
          </div>
        ))}
      </div>

      <div className="grid two plugin-foundation">
        <article className="card">
          <h3>{t('plugins.foundationTitle')}</h3>
          <p>{t('plugins.foundationText')}</p>
          <ul>
            <li>{t('plugins.manifest')}</li>
            <li>{t('plugins.versioning')}</li>
            <li>{t('plugins.hooks')}</li>
          </ul>
        </article>
        <article className="card">
          <h3>{t('plugins.folderTitle')}</h3>
          <p className="plugin-directory">{catalog?.directory ?? t('common.loading')}</p>
          <p className="muted small">{t('plugins.runtimeNote')}</p>
        </article>
      </div>
    </section>
  )
}

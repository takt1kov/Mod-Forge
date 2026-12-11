import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { checkBaseGame } from '../api'
import type { Settings } from '../storage'

type Props = {
  settings: Settings
  onChange: (patch: Partial<Settings>) => void
  onDetect: () => void
  busy: boolean
}

export default function SettingsPanel({ settings, onChange, onDetect, busy }: Props) {
  const { t } = useTranslation()
  const [valid, setValid] = useState<boolean | null>(null)

  useEffect(() => {
    let alive = true
    if (!settings.baseGamePath) {
      setValid(null)
      return
    }
    void checkBaseGame(settings.baseGamePath).then((result) => {
      if (alive) setValid(result)
    })
    return () => {
      alive = false
    }
  }, [settings.baseGamePath])

  return (
    <section className="panel">
      <header className="panel-head">
        <h1>{t('settings.title')}</h1>
        <span className="muted small">{t('settings.autosaved')}</span>
      </header>

      <div className="card">
        <h3>{t('settings.language')}</h3>
        <div className="segmented">
          <button
            className={settings.language === 'ru' ? 'active' : ''}
            onClick={() => onChange({ language: 'ru' })}
          >
            Русский
          </button>
          <button
            className={settings.language === 'en' ? 'active' : ''}
            onClick={() => onChange({ language: 'en' })}
          >
            English
          </button>
        </div>
      </div>

      <div className="card">
        <h3>{t('settings.baseGame')}</h3>
        <div className="row">
          <input
            className="input mono"
            value={settings.baseGamePath}
            placeholder="C:\Program Files (x86)\Steam\steamapps\common\Hearts of Iron IV"
            onChange={(event) => onChange({ baseGamePath: event.target.value })}
          />
          <button className="btn" onClick={onDetect} disabled={busy}>
            {busy ? t('common.searching') : t('common.detect')}
          </button>
        </div>
        <div className="row small">
          {settings.baseGamePath ? (
            valid === null ? null : valid ? (
              <span className="ok-text">{t('settings.detected')}</span>
            ) : (
              <span className="warn-text">{t('settings.notFound')}</span>
            )
          ) : (
            <span className="muted">{t('settings.baseGameHint')}</span>
          )}
        </div>
      </div>
    </section>
  )
}

import { useTranslation } from 'react-i18next'
import type { ModuleId } from './Sidebar'

type Props = {
  module: ModuleId
}

export default function ComingSoon({ module }: Props) {
  const { t } = useTranslation()

  return (
    <section className="panel">
      <header className="panel-head">
        <h1>{t(`modules.${module}.title`)}</h1>
        <span className="badge">{t('common.soon')}</span>
      </header>
      <p className="muted">{t(`modules.${module}.desc`)}</p>
      <div className="placeholder-box">{t('modules.soon')}</div>
    </section>
  )
}

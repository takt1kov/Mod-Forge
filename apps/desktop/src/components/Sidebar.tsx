import { useTranslation } from 'react-i18next'

export type ModuleId =
  | 'project'
  | 'files'
  | 'assets'
  | 'map'
  | 'focus'
  | 'plugins'
  | 'settings'

const items: Array<{ id: ModuleId; labelKey: string; soon?: boolean }> = [
  { id: 'project', labelKey: 'nav.project' },
  { id: 'files', labelKey: 'nav.editProject' },
  { id: 'assets', labelKey: 'nav.assets' },
  { id: 'map', labelKey: 'nav.map' },
  { id: 'plugins', labelKey: 'nav.plugins' },
  { id: 'settings', labelKey: 'nav.settings' },
]

type Props = {
  active: ModuleId
  onSelect: (id: ModuleId) => void
}

export default function Sidebar({ active, onSelect }: Props) {
  const { t } = useTranslation()

  return (
    <nav className="sidebar">
      <div className="sidebar-section">{t('nav.workbench')}</div>
      {items.map((item) => (
        <button
          key={item.id}
          className={`nav-item ${active === item.id ? 'active' : ''}`}
          onClick={() => onSelect(item.id)}
        >
          <span className={`nav-icon nav-icon-${item.id}`} aria-hidden />
          <span className="nav-label">{t(item.labelKey)}</span>
          {item.soon && <span className="badge">{t('common.soon')}</span>}
        </button>
      ))}
    </nav>
  )
}

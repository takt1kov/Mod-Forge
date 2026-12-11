import { useTranslation } from 'react-i18next'

export default function EventsPlaceholder() {
  const { t } = useTranslation()
  return (
    <div className="events-placeholder">
      <p>{t('events.placeholder')}</p>
    </div>
  )
}

import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { openMap, renderMap, renderProvinceIds } from '../../api'
import type { MapMeta } from '../../types'
import MapViewport from '../map/MapViewport'
import { CloseIcon } from '../map/Icons'

export type PickerKind = 'state' | 'country'

type Props = {
  root: string
  baseGame: string | null
  kind: PickerKind
  onPick: (value: string) => void
  onClose: () => void
}

export default function MapPicker({ root, baseGame, kind, onPick, onClose }: Props) {
  const { t } = useTranslation()
  const [meta, setMeta] = useState<MapMeta | null>(null)
  const [imageUrl, setImageUrl] = useState<string | null>(null)
  const [idsUrl, setIdsUrl] = useState<string | null>(null)
  const [loading, setLoading] = useState(true)
  const [error, setError] = useState<string | null>(null)

  useEffect(() => {
    let cancelled = false
    let img: string | null = null
    let ids: string | null = null
    ;(async () => {
      setLoading(true)
      setError(null)
      try {
        const data = await openMap(root, baseGame)
        if (cancelled) return
        setMeta(data)
        const [png, idPng] = await Promise.all([renderMap('political'), renderProvinceIds()])
        if (cancelled) return
        img = URL.createObjectURL(new Blob([png], { type: 'image/png' }))
        ids = URL.createObjectURL(new Blob([idPng], { type: 'image/png' }))
        setImageUrl(img)
        setIdsUrl(ids)
      } catch (cause) {
        if (!cancelled) setError(String(cause))
      } finally {
        if (!cancelled) setLoading(false)
      }
    })()
    return () => {
      cancelled = true
      if (img) URL.revokeObjectURL(img)
      if (ids) URL.revokeObjectURL(ids)
    }
  }, [root, baseGame])

  function handleSelect(stateId: number | null) {
    if (stateId === null || !meta) return
    const state = meta.states.find((s) => s.id === stateId)
    if (!state) return
    if (kind === 'state') {
      onPick(String(state.id))
      return
    }
    const tag = state.owner ?? state.controller
    if (!tag) {
      setError(t('focus.picker.noOwner', 'This state has no owner/controller tag'))
      return
    }
    onPick(tag.toUpperCase())
  }

  return (
    <div className="picker-overlay" onClick={onClose}>
      <div className="picker-card" onClick={(e) => e.stopPropagation()}>
        <header className="picker-head">
          <div>
            <h2>
              {kind === 'state'
                ? t('focus.picker.pickState', 'Pick a state')
                : t('focus.picker.pickCountry', 'Pick a country')}
            </h2>
            <p className="muted small">
              {kind === 'state'
                ? t('focus.picker.stateHint', 'Click a state on the political map to insert its id.')
                : t('focus.picker.countryHint', 'Click a state to insert its owner country tag.')}
            </p>
          </div>
          <button className="icon-btn" onClick={onClose}>
            <CloseIcon size={16} />
          </button>
        </header>
        {error && <div className="notice error small">{error}</div>}
        <div className="picker-map">
          {loading && (
            <div className="map-overlay">
              <div className="map-overlay-card">
                <div className="spinner" />
                <span>{t('focus.loading')}</span>
              </div>
            </div>
          )}
          {!loading && meta && (
            <MapViewport
              meta={meta}
              imageUrl={imageUrl}
              idsUrl={idsUrl}
              selectedState={null}
              onSelect={handleSelect}
            />
          )}
          {!loading && !meta && !error && (
            <div className="map-overlay">
              <div className="map-overlay-card error">
                <p className="muted small">{t('focus.picker.noMap', 'Map data unavailable')}</p>
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  )
}

import { useCallback, useEffect, useRef, useState } from 'react'
import type { PointerEvent as ReactPointerEvent } from 'react'
import { useTranslation } from 'react-i18next'
import type { MapMeta, MapState } from '../../types'
import { FitIcon, MinusIcon, PlusIcon } from './Icons'

type View = { scale: number; x: number; y: number }

type Props = {
  meta: MapMeta
  imageUrl: string | null
  idsUrl: string | null
  selectedState: MapState | null
  onSelect: (stateId: number | null) => void
}

const MIN_SCALE = 0.02
const MAX_SCALE = 6

function clamp(value: number, min: number, max: number) {
  return Math.min(max, Math.max(min, value))
}

export default function MapViewport({
  meta,
  imageUrl,
  idsUrl,
  selectedState,
  onSelect,
}: Props) {
  const { t } = useTranslation()
  const wrapRef = useRef<HTMLDivElement>(null)
  const idDataRef = useRef<ImageData | null>(null)
  const dragRef = useRef<{
    startX: number
    startY: number
    baseX: number
    baseY: number
    moved: boolean
  } | null>(null)
  const userAdjustedRef = useRef(false)
  const [view, setView] = useState<View>({ scale: 1, x: 0, y: 0 })
  const [hover, setHover] = useState<{
    x: number
    y: number
    province: number
    stateId: number
  } | null>(null)
  const [grabbing, setGrabbing] = useState(false)

  const stateById = new Map(meta.states.map((state) => [state.id, state]))

  const fit = useCallback(() => {
    const el = wrapRef.current
    if (!el) return
    userAdjustedRef.current = false
    const { width, height } = el.getBoundingClientRect()
    if (!width || !height) return
    const scale = Math.min(width / meta.width, height / meta.height) * 0.98
    setView({
      scale,
      x: (width - meta.width * scale) / 2,
      y: (height - meta.height * scale) / 2,
    })
  }, [meta.width, meta.height])

  useEffect(() => {
    userAdjustedRef.current = false
    const frame = requestAnimationFrame(fit)
    return () => cancelAnimationFrame(frame)
  }, [fit])

  useEffect(() => {
    const el = wrapRef.current
    if (!el) return
    const observer = new ResizeObserver(() => {
      if (!userAdjustedRef.current) fit()
    })
    observer.observe(el)
    return () => observer.disconnect()
  }, [fit])

  useEffect(() => {
    const el = wrapRef.current
    if (!el) return
    const onWheel = (event: WheelEvent) => {
      event.preventDefault()
      userAdjustedRef.current = true
      const rect = el.getBoundingClientRect()
      const mx = event.clientX - rect.left
      const my = event.clientY - rect.top
      setView((current) => {
        const factor = Math.exp(-event.deltaY * 0.0015)
        const scale = clamp(current.scale * factor, MIN_SCALE, MAX_SCALE)
        const ratio = scale / current.scale
        return {
          scale,
          x: mx - (mx - current.x) * ratio,
          y: my - (my - current.y) * ratio,
        }
      })
    }
    el.addEventListener('wheel', onWheel, { passive: false })
    return () => el.removeEventListener('wheel', onWheel)
  }, [])

  useEffect(() => {
    if (!idsUrl) {
      idDataRef.current = null
      return
    }
    let cancelled = false
    const img = new Image()
    img.src = idsUrl
    img.onload = () => {
      if (cancelled) return
      const canvas = document.createElement('canvas')
      canvas.width = img.naturalWidth
      canvas.height = img.naturalHeight
      const ctx = canvas.getContext('2d', { willReadFrequently: true })
      if (!ctx) return
      ctx.drawImage(img, 0, 0)
      try {
        idDataRef.current = ctx.getImageData(0, 0, canvas.width, canvas.height)
      } catch {
        idDataRef.current = null
      }
    }
    return () => {
      cancelled = true
      img.src = ''
    }
  }, [idsUrl])

  function sampleAt(clientX: number, clientY: number) {
    const el = wrapRef.current
    const data = idDataRef.current
    if (!el || !data) return null
    const rect = el.getBoundingClientRect()
    const px = Math.floor((clientX - rect.left - view.x) / view.scale)
    const py = Math.floor((clientY - rect.top - view.y) / view.scale)
    if (px < 0 || py < 0 || px >= data.width || py >= data.height) return null
    const offset = (py * data.width + px) * 4
    const province =
      (data.data[offset] << 16) | (data.data[offset + 1] << 8) | data.data[offset + 2]
    const stateId = meta.provinceStates[province] ?? 0
    return { province, stateId: stateId === 0 ? 0 : stateId }
  }

  function zoomBy(factor: number) {
    const el = wrapRef.current
    if (!el) return
    userAdjustedRef.current = true
    const rect = el.getBoundingClientRect()
    const mx = rect.width / 2
    const my = rect.height / 2
    setView((current) => {
      const scale = clamp(current.scale * factor, MIN_SCALE, MAX_SCALE)
      const ratio = scale / current.scale
      return {
        scale,
        x: mx - (mx - current.x) * ratio,
        y: my - (my - current.y) * ratio,
      }
    })
  }

  function handlePointerDown(event: ReactPointerEvent<HTMLDivElement>) {
    if (event.button !== 0) return
    try {
      wrapRef.current?.setPointerCapture(event.pointerId)
    } catch {
      // Synthetic pointers (tests) cannot be captured.
    }
    dragRef.current = {
      startX: event.clientX,
      startY: event.clientY,
      baseX: view.x,
      baseY: view.y,
      moved: false,
    }
    setGrabbing(true)
  }

  function handlePointerMove(event: ReactPointerEvent<HTMLDivElement>) {
    const drag = dragRef.current
    if (drag) {
      const dx = event.clientX - drag.startX
      const dy = event.clientY - drag.startY
      if (Math.abs(dx) > 3 || Math.abs(dy) > 3) drag.moved = true
      if (drag.moved) {
        userAdjustedRef.current = true
        setView((current) => ({ ...current, x: drag.baseX + dx, y: drag.baseY + dy }))
      }
      setHover(null)
      return
    }
    const sample = sampleAt(event.clientX, event.clientY)
    const rect = wrapRef.current?.getBoundingClientRect()
    if (sample && sample.stateId && rect) {
      setHover({
        x: event.clientX - rect.left,
        y: event.clientY - rect.top,
        province: sample.province,
        stateId: sample.stateId,
      })
    } else {
      setHover(null)
    }
  }

  function handlePointerUp(event: ReactPointerEvent<HTMLDivElement>) {
    const drag = dragRef.current
    dragRef.current = null
    setGrabbing(false)
    if (!drag || drag.moved) return
    const sample = sampleAt(event.clientX, event.clientY)
    onSelect(sample && sample.stateId ? sample.stateId : null)
  }

  const hoverState = hover ? stateById.get(hover.stateId) : undefined
  const bbox = selectedState?.bbox

  return (
    <div
      ref={wrapRef}
      className={`map-viewport ${grabbing ? 'grabbing' : ''}`}
      onPointerDown={handlePointerDown}
      onPointerMove={handlePointerMove}
      onPointerUp={handlePointerUp}
      onPointerCancel={() => {
        dragRef.current = null
        setGrabbing(false)
      }}
      onPointerLeave={() => {
        setHover(null)
        dragRef.current = null
        setGrabbing(false)
      }}
    >
      {imageUrl ? (
        <img
          className="map-image"
          src={imageUrl}
          alt={t('map.title')}
          draggable={false}
          style={{
            width: meta.width,
            height: meta.height,
            transform: `translate(${view.x}px, ${view.y}px) scale(${view.scale})`,
          }}
        />
      ) : (
        <div className="map-blank" />
      )}

      {bbox && (
        <div
          className="map-selection"
          style={{
            left: view.x + bbox[0] * view.scale,
            top: view.y + bbox[1] * view.scale,
            width: (bbox[2] - bbox[0] + 1) * view.scale,
            height: (bbox[3] - bbox[1] + 1) * view.scale,
          }}
        />
      )}

      {hover && hoverState && (
        <div className="map-tooltip" style={{ left: hover.x + 16, top: hover.y + 16 }}>
          <span className="map-tooltip-name">
            {hoverState.name ?? t('map.state', { id: hoverState.id })}
          </span>
          <span className="map-tooltip-meta">
            {hoverState.owner ?? t('map.noOwner')} · {t('map.province', { id: hover.province })}
          </span>
        </div>
      )}

      <div className="map-zoom">
        <button className="map-zoom-btn" onClick={() => zoomBy(1.35)} title={t('map.zoomIn')}>
          <PlusIcon size={16} />
        </button>
        <button className="map-zoom-btn" onClick={() => zoomBy(1 / 1.35)} title={t('map.zoomOut')}>
          <MinusIcon size={16} />
        </button>
        <button className="map-zoom-btn" onClick={fit} title={t('map.fit')}>
          <FitIcon size={16} />
        </button>
      </div>

    </div>
  )
}

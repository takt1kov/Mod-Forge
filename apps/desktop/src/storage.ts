import type { ProjectInfo } from './types'

export type Settings = {
  language: 'ru' | 'en'
  baseGamePath: string
}

export type Recent = {
  root: string
  name: string
  openedAt: number
  dependencyRoots?: string[]
}

const SETTINGS_KEY = 'modforge.settings.v1'
const RECENT_KEY = 'modforge.recent.v1'

export function loadSettings(): Settings {
  try {
    const raw = localStorage.getItem(SETTINGS_KEY)
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<Settings>
      return {
        language: parsed.language === 'en' ? 'en' : 'ru',
        baseGamePath: typeof parsed.baseGamePath === 'string' ? parsed.baseGamePath : '',
      }
    }
  } catch {
    /* ignore corrupted settings */
  }
  return { language: 'ru', baseGamePath: '' }
}

export function saveSettings(settings: Settings) {
  localStorage.setItem(SETTINGS_KEY, JSON.stringify(settings))
  localStorage.setItem('modforge.language', settings.language)
}

export function loadRecent(): Recent[] {
  try {
    const raw = localStorage.getItem(RECENT_KEY)
    if (raw) {
      const parsed: unknown = JSON.parse(raw)
      if (Array.isArray(parsed)) {
        return parsed
          .filter(
            (item): item is Recent =>
              typeof item === 'object' &&
              item !== null &&
              typeof (item as Recent).root === 'string' &&
              typeof (item as Recent).name === 'string' &&
              ((item as Recent).dependencyRoots === undefined || Array.isArray((item as Recent).dependencyRoots)),
          )
          .slice(0, 8)
      }
    }
  } catch {
    /* ignore corrupted recent list */
  }
  return []
}

export function pushRecent(project: ProjectInfo): Recent[] {
  const entry: Recent = { root: project.root, name: project.name, openedAt: Date.now(), dependencyRoots: project.dependencyRoots ?? [] }
  const next = [entry, ...loadRecent().filter((item) => item.root !== project.root)].slice(0, 8)
  localStorage.setItem(RECENT_KEY, JSON.stringify(next))
  return next
}

import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import CodeMirror from '@uiw/react-codemirror'
import { EditorView } from '@codemirror/view'
import type { MouseEvent } from 'react'
import {
  assetThumb,
  assetsRoot,
  countryFlagThumbnail,
  countryFlagIdeologies,
  convertFlag,
  isImageName,
  isTauri,
  listAssets,
  listCountryFiles,
  openAssetsDirectory,
  convertIdeologyFlag,
  readProjectFile,
  saveProjectFile,
  validateFile,
} from '../../api'
import type { AssetEntry, FileContent } from '../../types'
import { pdxExtensions } from '../../editor/pdx'

type Country = {
  tag: string
  name: string
  englishName: string
  russianName: string
  definitionPath: string
  historyPath: string
  englishLocPath: string
  russianLocPath: string
}

type IdeologyValue = { id: string; value: string }
type ScriptTab = 'country' | 'history' | 'ideologies'
type HoveredColor = { line: number; rgb: [number, number, number]; target: 'script' | 'ideologies'; x: number; y: number }
type NameDialog = { stage: 'choose' } | { stage: 'edit'; language: 'english' | 'russian'; value: string }

type Props = { root: string; baseGame: string | null; dependencyRoots?: string[]; onExit: () => void }

const defaultIdeologies = ['democratic', 'communism', 'fascism', 'neutrality']
const EMPTY_DEPENDENCY_ROOTS: string[] = []

function ideologyDraftKey(root: string, path: string): string {
  return `modforge:ideology-draft:${encodeURIComponent(root)}:${encodeURIComponent(path)}`
}

function parseCountryTags(text: string): Array<[string, string]> {
  const result: Array<[string, string]> = []
  for (const line of text.split(/\r?\n/)) {
    const match = /^\s*([A-Za-z0-9]{2,5})\s*=\s*"([^"]+)"/.exec(line)
    if (match) result.push([match[1].toUpperCase(), match[2]])
  }
  return result
}

function blockRange(text: string, blockName: string): { open: number; close: number } | null {
  let open = -1
  let quote = false
  let comment = false
  for (let i = 0; i < text.length; i += 1) {
    const char = text[i]
    if (comment) {
      if (char === '\n') comment = false
      continue
    }
    if (quote) {
      if (char === '"' && text[i - 1] !== '\\') quote = false
      continue
    }
    if (char === '#') { comment = true; continue }
    if (char === '"') { quote = true; continue }
    if (text.startsWith(blockName, i) && !/[A-Za-z0-9_]/.test(text[i - 1] ?? '')) {
      const assignment = new RegExp(`^${blockName}\\s*=\\s*\\{`).exec(text.slice(i))
      if (assignment) {
        open = text.indexOf('{', i)
        break
      }
    }
  }
  if (open < 0) return null
  let depth = 0
  quote = false
  comment = false
  for (let i = open; i < text.length; i += 1) {
    const char = text[i]
    if (comment) {
      if (char === '\n') comment = false
      continue
    }
    if (quote) {
      if (char === '"' && text[i - 1] !== '\\') quote = false
      continue
    }
    if (char === '#') comment = true
    else if (char === '"') quote = true
    else if (char === '{') depth += 1
    else if (char === '}') {
      depth -= 1
      if (depth === 0) return { open, close: i }
    }
  }
  return null
}

function ideologyGroupIds(text: string): string[] {
  const range = blockRange(text, 'ideologies')
  if (!range) return []
  const body = text.slice(range.open + 1, range.close)
  const ids: string[] = []
  let depth = 0
  let quote = false
  let comment = false
  for (let i = 0; i < body.length; i += 1) {
    const char = body[i]
    if (comment) { if (char === '\n') comment = false; continue }
    if (quote) { if (char === '"' && body[i - 1] !== '\\') quote = false; continue }
    if (char === '#') { comment = true; continue }
    if (char === '"') { quote = true; continue }
    if (depth === 0 && /[A-Za-z0-9_]/.test(char)) {
      const match = /^([A-Za-z0-9_.-]+)\s*=\s*\{/.exec(body.slice(i))
      if (match) {
        ids.push(match[1])
        i += match[0].lastIndexOf('{')
        depth = 1
        continue
      }
    }
    if (char === '{') depth += 1
    else if (char === '}') depth = Math.max(0, depth - 1)
  }
  return [...new Set(ids)]
}

const rgbPattern = /(\bcolor\s*=\s*(?:rgb\s*)?\{\s*)(\d+)(\s+)(\d+)(\s+)(\d+)(\s*\})/i

function rgbAtLine(line: string): [number, number, number] | null {
  const match = rgbPattern.exec(line)
  if (!match) return null
  const rgb = [Number(match[2]), Number(match[4]), Number(match[6])]
  if (rgb.some((value) => value < 0 || value > 255)) return null
  return rgb as [number, number, number]
}

function colorHex([red, green, blue]: [number, number, number]): string {
  return `#${[red, green, blue].map((value) => Math.round(value).toString(16).padStart(2, '0')).join('')}`
}

function flagSourceStorageKey(root: string): string {
  return `modforge:country-flag-assets:${encodeURIComponent(root)}`
}

function storedFlagSource(root: string, tag: string): string | null {
  try {
    const mapping = JSON.parse(localStorage.getItem(flagSourceStorageKey(root)) ?? '{}') as Record<string, string>
    return mapping[tag] ?? null
  } catch {
    return null
  }
}

function ideologyFlagSourcesKey(root: string): string {
  return `modforge:country-ideology-flag-assets:${encodeURIComponent(root)}`
}

function storedIdeologyFlagSources(root: string, tag: string): Record<string, string> {
  try {
    const mapping = JSON.parse(localStorage.getItem(ideologyFlagSourcesKey(root)) ?? '{}') as Record<string, Record<string, string>>
    return mapping[tag] ?? {}
  } catch {
    return {}
  }
}

function saveIdeologyFlagSources(root: string, tag: string, sources: Record<string, string>) {
  try {
    const key = ideologyFlagSourcesKey(root)
    const mapping = JSON.parse(localStorage.getItem(key) ?? '{}') as Record<string, Record<string, string>>
    mapping[tag] = sources
    localStorage.setItem(key, JSON.stringify(mapping))
  } catch { /* Ignore unavailable local storage. */ }
}

function saveFlagSource(root: string, tag: string, relative: string | null) {
  try {
    const key = flagSourceStorageKey(root)
    const mapping = JSON.parse(localStorage.getItem(key) ?? '{}') as Record<string, string>
    if (relative) mapping[tag] = relative
    else delete mapping[tag]
    localStorage.setItem(key, JSON.stringify(mapping))
  } catch { /* Ignore unavailable local storage. */ }
}

function parseIdeologies(text: string): IdeologyValue[] {
  const range = blockRange(text, 'set_popularities')
  if (!range) return defaultIdeologies.map((id) => ({ id, value: '0' }))
  const body = text.slice(range.open + 1, range.close)
  const result: IdeologyValue[] = []
  const pattern = /(?:^|\s)([A-Za-z0-9_.-]+)\s*=\s*(-?\d+(?:\.\d+)?)/g
  for (const match of body.matchAll(pattern)) result.push({ id: match[1], value: match[2] })
  return result.length ? result : defaultIdeologies.map((id) => ({ id, value: '0' }))
}

function rulingParty(text: string): string {
  const range = blockRange(text, 'set_politics')
  if (!range) return 'democratic'
  return /\bruling_party\s*=\s*([^\s#{}]+)/.exec(text.slice(range.open, range.close + 1))?.[1] ?? 'democratic'
}

function updatePolitics(text: string, values: IdeologyValue[], ruling: string): string {
  let result = text
  let range = blockRange(result, 'set_popularities')
  const known = new Set<string>()
  if (range) {
    const body = result.slice(range.open + 1, range.close)
    const pattern = /([A-Za-z0-9_.-]+\s*=\s*)(-?\d+(?:\.\d+)?)/g
    const patched = body.replace(pattern, (full, prefix: string, _number: string) => {
      const id = /^\s*([A-Za-z0-9_.-]+)/.exec(prefix)?.[1]
      const value = values.find((item) => item.id === id)
      if (!value) return full
      known.add(id!)
      return `${prefix}${value.value || '0'}`
    })
    const additions = values.filter((item) => !known.has(item.id))
    const extra = additions.map((item) => `\n\t${item.id} = ${item.value || '0'}`).join('')
    result = `${result.slice(0, range.open + 1)}${patched}${extra}\n${result.slice(range.close)}`
  } else {
    const block = `\nset_popularities = {${values.map((item) => `\n\t${item.id} = ${item.value || '0'}`).join('')}\n}\n`
    result += block
  }

  range = blockRange(result, 'set_politics')
  if (range) {
    const body = result.slice(range.open, range.close + 1)
    if (/\bruling_party\s*=/.test(body)) {
      const updated = body.replace(/(\bruling_party\s*=\s*)([^\s#{}]+)/, `$1${ruling}`)
      result = `${result.slice(0, range.open)}${updated}${result.slice(range.close + 1)}`
    } else {
      result = `${result.slice(0, range.close)}\n\truling_party = ${ruling}\n${result.slice(range.close)}`
    }
  } else {
    result += `\nset_politics = {\n\truling_party = ${ruling}\n}\n`
  }
  return result
}

function cleanName(path: string): string {
  return path.split('/').pop()?.replace(/\.txt$/i, '').replace(/^[A-Z0-9]{2,5}\s*-\s*/, '').replace(/_/g, ' ') ?? ''
}

function editCountryNameLocalization(text: string, tag: string, language: 'english' | 'russian', value: string): string {
  const header = language === 'english' ? 'l_english:' : 'l_russian:'
  const safeValue = value.replace(/\\/g, '\\\\').replace(/"/g, '\\"')
  let result = text
  if (!new RegExp(`^\\s*${header}`, 'm').test(result)) result = `${header}\n${result}`
  for (const key of [tag, `${tag}_DEF`]) {
    const pattern = new RegExp(`(^[ \\t]*${key}[ \\t]*:[ \\t]*\\d*[ \\t]*")((?:\\\\.|[^"\\\\])*)(")`, 'm')
    if (pattern.test(result)) result = result.replace(pattern, (_full, prefix: string, _old: string, suffix: string) => `${prefix}${safeValue}${suffix}`)
    else result = `${result.trimEnd()}\n ${key}:0 "${safeValue}"\n`
  }
  return result
}

export default function CountryWorkspace({ root, baseGame, dependencyRoots = EMPTY_DEPENDENCY_ROOTS, onExit }: Props) {
  const { t, i18n } = useTranslation()
  const [countries, setCountries] = useState<Country[]>([])
  const [selectedTag, setSelectedTag] = useState('')
  const [flagUrl, setFlagUrl] = useState<string | null>(null)
  const [flagSource, setFlagSource] = useState<string | null>(null)
  const [useExportedFlagPreview, setUseExportedFlagPreview] = useState(false)
  const [flagVersion, setFlagVersion] = useState(0)
  const [flagPickerOpen, setFlagPickerOpen] = useState(false)
  const [ideologyFlagDialogOpen, setIdeologyFlagDialogOpen] = useState(false)
  const [flagIdeologies, setFlagIdeologies] = useState<string[]>([])
  const [ideologyFlagAssignments, setIdeologyFlagAssignments] = useState<Record<string, string>>({})
  const [discoveredFlagIdeologies, setDiscoveredFlagIdeologies] = useState<string[]>([])
  const [flagSaveProgress, setFlagSaveProgress] = useState(0)
  const ideologyFlagRowsRef = useRef<HTMLDivElement | null>(null)
  const [flagAssets, setFlagAssets] = useState<AssetEntry[]>([])
  const [flagAssetPath, setFlagAssetPath] = useState('')
  const [flagPreviewPath, setFlagPreviewPath] = useState('')
  const [flagAssetsRoot, setFlagAssetsRoot] = useState('')
  const [flagAssetPreview, setFlagAssetPreview] = useState<string | null>(null)
  const [flagAssetsLoading, setFlagAssetsLoading] = useState(false)
  const [flagSaving, setFlagSaving] = useState(false)
  const [flagError, setFlagError] = useState('')
  const [flagNotice, setFlagNotice] = useState('')
  const [flagSearch, setFlagSearch] = useState('')
  const [nameDialog, setNameDialog] = useState<NameDialog | null>(null)
  const [savingName, setSavingName] = useState(false)
  const [nameMessage, setNameMessage] = useState('')
  const [filter, setFilter] = useState('')
  const [loading, setLoading] = useState(true)
  const [loadError, setLoadError] = useState('')
  const [tab, setTab] = useState<'politics' | 'scripts' | 'ideologies'>('politics')
  const [scriptTab, setScriptTab] = useState<ScriptTab>('country')
  const [countryScript, setCountryScript] = useState<FileContent | null>(null)
  const [historyScript, setHistoryScript] = useState<FileContent | null>(null)
  const [ideologyScript, setIdeologyScript] = useState<FileContent | null>(null)
  const [ideologyPaths, setIdeologyPaths] = useState<string[]>([])
  const [ideologyPath, setIdeologyPath] = useState('')
  const [ideologySavedContent, setIdeologySavedContent] = useState<string | null>(null)
  const [knownIdeologyIds, setKnownIdeologyIds] = useState<string[]>([])
  const [ideologyValues, setIdeologyValues] = useState<IdeologyValue[]>([])
  const [ideologyToAdd, setIdeologyToAdd] = useState('')
  const [ruling, setRuling] = useState('democratic')
  const [hoveredColor, setHoveredColor] = useState<HoveredColor | null>(null)
  const colorHideTimer = useRef<number | null>(null)
  const [ideologyEditorView, setIdeologyEditorView] = useState<EditorView | null>(null)
  const [scriptEditorView, setScriptEditorView] = useState<EditorView | null>(null)
  const [dirtyScript, setDirtyScript] = useState(false)
  const [saving, setSaving] = useState(false)
  const [message, setMessage] = useState('')
  const autoSaveState = useRef<{ file: FileContent | null; saved: string | null; saving: boolean }>({ file: null, saved: null, saving: false })

  const selected = countries.find((country) => country.tag === selectedTag) ?? null
  const currentScript = scriptTab === 'country' ? countryScript : scriptTab === 'history' ? historyScript : ideologyScript
  const setCurrentScript = scriptTab === 'country' ? setCountryScript : scriptTab === 'history' ? setHistoryScript : setIdeologyScript
  const filteredFlagAssets = flagAssets.filter((asset) =>
    `${asset.name} ${asset.relPath}`.toLowerCase().includes(flagSearch.toLowerCase()),
  )
  const ideologyFlagSetComplete = flagIdeologies.length > 0 &&
    flagIdeologies.every((ideology) => Boolean(ideologyFlagAssignments[ideology]))
  const availableIdeologies = [...new Set([...defaultIdeologies, ...knownIdeologyIds])]
    .filter((id) => !ideologyValues.some((item) => item.id === id))

  useEffect(() => {
    autoSaveState.current = { file: ideologyScript, saved: ideologySavedContent, saving }
  }, [ideologyScript, ideologySavedContent, saving])

  useEffect(() => {
    const timer = window.setInterval(() => {
      const snapshot = autoSaveState.current
      if (!snapshot.file || snapshot.saving || snapshot.file.content === snapshot.saved) return
      const file = snapshot.file
      void (async () => {
        autoSaveState.current.saving = true
        setSaving(true)
        try {
          const issues = await validateFile(file.path, file.content)
          const errors = issues.filter((issue) => issue.severity === 'error')
          if (errors.length) throw new Error(errors.map((issue) => `${issue.line}: ${issue.message}`).join('\n'))
          await saveProjectFile(root, file.path, file.content, file.hadBom, file.eol)
          localStorage.removeItem(ideologyDraftKey(root, file.path))
          const savedFile = { ...file, source: 'mod' as const, readOnly: false }
          setIdeologyScript((current) => current?.path === file.path ? savedFile : current)
          setIdeologySavedContent(file.content)
          setMessage(t('countries.autoSaved'))
        } catch (cause) {
          setMessage(t('countries.autoSaveFailed', { msg: String(cause) }))
        } finally {
          autoSaveState.current.saving = false
          setSaving(false)
        }
      })()
    }, 180_000)
    return () => window.clearInterval(timer)
  }, [root, t])

  const loadCountries = useCallback(async () => {
    setLoading(true)
    setLoadError('')
    try {
      const [modFiles, baseFiles] = await Promise.all([
        listCountryFiles(root, dependencyRoots),
        baseGame ? listCountryFiles(baseGame).catch(() => []) : Promise.resolve([]),
      ])
      const files = [...new Set([...modFiles, ...baseFiles])]
      const tagFiles = files.filter((path) => /^common\/country_tags\/.*\.txt$/i.test(path))
      const mappings = new Map<string, string>()
      for (const path of tagFiles) {
        try {
          const file = await readProjectFile(root, baseGame, path, dependencyRoots)
          for (const [tag, definition] of parseCountryTags(file.content)) {
            if (!mappings.has(tag)) mappings.set(tag, definition)
          }
        } catch {
          // Ignore a stale or unreadable mapping file and continue with others.
        }
      }

      const locPaths = files.filter((path) => /locali[sz]ation\/(english|russian)\/.*countr.*\.ya?ml$/i.test(path))
      locPaths.sort((a, b) => Number(/countries_l_(?:english|russian)/i.test(b)) - Number(/countries_l_(?:english|russian)/i.test(a)))
      const names = new Map<string, { english?: string; russian?: string; englishDef?: string; russianDef?: string }>()
      for (const path of locPaths) {
        try {
          const file = await readProjectFile(root, baseGame, path, dependencyRoots)
          const language = /locali[sz]ation\/english\//i.test(path) ? 'english' : 'russian'
          for (const line of file.content.split(/\r?\n/)) {
            const match = /^\s*([A-Z0-9]+)(_DEF|_ADJ)?\s*:\s*\d*\s*"(.*)"/.exec(line)
            if (!match || match[2] === '_ADJ') continue
            const values = names.get(match[1]) ?? {}
            const key = language === 'english'
              ? (match[2] === '_DEF' ? 'englishDef' : 'english')
              : (match[2] === '_DEF' ? 'russianDef' : 'russian')
            if (!values[key]) values[key] = match[3]
            names.set(match[1], values)
          }
        } catch {
          // A missing localisation file does not prevent editing the country.
        }
      }

      const historyPaths = files.filter((path) => /^history\/countries\/.*\.txt$/i.test(path))
      const definitionPaths = files.filter((path) => /^common\/countries\/.*\.txt$/i.test(path))
      const englishLocPath = locPaths.find((path) => /locali[sz]ation\/english\//i.test(path)) ?? 'localisation/english/countries_l_english.yml'
      const russianLocPath = locPaths.find((path) => /locali[sz]ation\/russian\//i.test(path)) ?? 'localisation/russian/countries_l_russian.yml'
      const result = [...mappings.entries()].map(([tag, mapped]) => {
        const definitionPath = mapped.startsWith('common/') ? mapped : `common/${mapped}`
        const historyPath = historyPaths.find((path) => {
          const stem = path.split('/').pop()?.replace(/\.txt$/i, '') ?? ''
          return stem.toUpperCase() === tag || new RegExp(`^${tag}(?:\\s|_|-)`, 'i').test(stem)
        }) ?? ''
        const localized = names.get(tag)
        const fallbackName = cleanName(definitionPath) || tag
        const englishName = localized?.englishDef ?? localized?.english ?? fallbackName
        const russianName = localized?.russianDef ?? localized?.russian ?? englishName
        const name = i18n.language === 'en' ? englishName : russianName
        return { tag, name, englishName, russianName, definitionPath, historyPath, englishLocPath, russianLocPath }
      }).filter((country) => {
        return definitionPaths.some((path) => path.toLowerCase() === country.definitionPath.toLowerCase()) ||
          historyPaths.some((path) => path.toLowerCase() === country.historyPath.toLowerCase())
      }).sort((a, b) => a.tag.localeCompare(b.tag))
      setCountries(result)
      setSelectedTag((current) => result.some((item) => item.tag === current) ? current : result[0]?.tag ?? '')
      if (result.length === 0) setLoadError(t('countries.noCountries'))
    } catch (cause) {
      setLoadError(String(cause))
    } finally {
      setLoading(false)
    }
  }, [root, baseGame, dependencyRoots, i18n.language, t])

  useEffect(() => { void loadCountries() }, [loadCountries])

  useEffect(() => {
    let cancelled = false
    let url: string | null = null
    setFlagUrl(null)
    setFlagSource(null)
    if (!selected) return
    void (async () => {
      const source = useExportedFlagPreview ? null : storedIdeologyFlagSources(root, selected.tag)[ruling] ?? storedFlagSource(root, selected.tag)
      if (source) {
        try {
          const image = await assetThumb(source)
          if (cancelled) return
          url = URL.createObjectURL(new Blob([image]))
          setFlagUrl(url)
          setFlagSource(source)
          return
        } catch {
          saveFlagSource(root, selected.tag, null)
        }
      }
      const bytes = await countryFlagThumbnail(root, baseGame, selected.tag, ruling, dependencyRoots)
      if (cancelled || !bytes?.length) return
      url = URL.createObjectURL(new Blob([new Uint8Array(bytes)], { type: 'image/png' }))
      setFlagUrl(url)
    })().catch(() => {})
    return () => {
      cancelled = true
      if (url) URL.revokeObjectURL(url)
    }
  }, [selectedTag, root, baseGame, dependencyRoots, ruling, flagVersion, useExportedFlagPreview])

  useEffect(() => {
    let cancelled = false
    let url: string | null = null
    setFlagAssetPreview(null)
    const previewPath = ideologyFlagDialogOpen ? flagPreviewPath : flagAssetPath
    if ((!flagPickerOpen && !ideologyFlagDialogOpen) || !previewPath) return
    void assetThumb(previewPath).then((image) => {
      if (cancelled) return
      url = URL.createObjectURL(new Blob([image]))
      setFlagAssetPreview(url)
    }).catch((cause) => {
      if (!cancelled) setFlagError(String(cause))
    })
    return () => {
      cancelled = true
      if (url) URL.revokeObjectURL(url)
    }
  }, [flagPickerOpen, ideologyFlagDialogOpen, flagAssetPath, flagPreviewPath])

  useEffect(() => {
    let cancelled = false
    setCountryScript(null)
    setHistoryScript(null)
    setIdeologyValues([])
    setRuling('democratic')
    setDirtyScript(false)
    setMessage('')
    if (!selected) return

    const paths = [
      selected.definitionPath,
      selected.historyPath || `history/countries/${selected.tag} - ${selected.name}.txt`,
    ]
    void Promise.all(paths.map((path) => readProjectFile(root, baseGame, path, dependencyRoots).catch(() => null))).then(([definition, history]) => {
      if (cancelled) return
      setCountryScript(definition)
      setHistoryScript(history ?? {
        path: paths[1], source: 'mod', content: '', hadBom: false, eol: 'crlf', readOnly: false,
      })
      const historyText = history?.content ?? ''
      setIdeologyValues(parseIdeologies(historyText))
      setRuling(rulingParty(historyText))
    })
    return () => { cancelled = true }
  }, [selectedTag, root, baseGame, dependencyRoots])

  useEffect(() => {
    if (!ideologyPath) return
    let cancelled = false
    setIdeologyScript(null)
    setIdeologySavedContent(null)
    setHoveredColor(null)
    void readProjectFile(root, baseGame, ideologyPath, dependencyRoots).then((file) => {
      if (!cancelled) {
        const draft = localStorage.getItem(ideologyDraftKey(root, file.path))
        const restored = draft && draft !== file.content ? { ...file, content: draft } : file
        setIdeologyScript(restored)
        setIdeologySavedContent(file.content)
        if (restored !== file) {
          setDirtyScript(true)
          setMessage(t('countries.draftRestored'))
        }
      }
    }).catch(() => { if (!cancelled) setIdeologyScript(null) })
    return () => { cancelled = true }
  }, [ideologyPath, root, baseGame, dependencyRoots])

  useEffect(() => {
    let cancelled = false
    void Promise.all([listCountryFiles(root, dependencyRoots), baseGame ? listCountryFiles(baseGame).catch(() => []) : Promise.resolve([])])
      .then(([modFiles, baseFiles]) => {
        const available = [...new Set([...modFiles, ...baseFiles])].filter((path) => /^common\/ideologies\/.*\.txt$/i.test(path))
        if (!cancelled) {
          setIdeologyPaths(available)
          setIdeologyPath(available.find((path) => path.toLowerCase().endsWith('/00_ideologies.txt')) ?? available[0] ?? '')
        }
        return Promise.all(available.map((path) => readProjectFile(root, baseGame, path, dependencyRoots).catch(() => null)))
      })
      .then((files) => {
        if (cancelled) return
        setKnownIdeologyIds([...new Set(files.flatMap((file) => file ? ideologyGroupIds(file.content) : []))])
      })
    return () => { cancelled = true }
  }, [root, baseGame, dependencyRoots])

  const filteredCountries = useMemo(() => {
    const needle = filter.trim().toLowerCase()
    return countries.filter((country) => !needle || country.tag.toLowerCase().includes(needle) || country.name.toLowerCase().includes(needle))
  }, [countries, filter])

  const activeScriptPath = currentScript?.path ?? (scriptTab === 'country' ? selected?.definitionPath : scriptTab === 'history' ? selected?.historyPath : ideologyPath) ?? ''

  async function saveScript(content?: string, file?: FileContent | null, target?: ScriptTab) {
    const saveTarget = target ?? (tab === 'ideologies' ? 'ideologies' : scriptTab)
    const sourceFile = file === undefined
      ? saveTarget === 'country' ? countryScript : saveTarget === 'history' ? historyScript : ideologyScript
      : file
    const sourceContent = content ?? sourceFile?.content ?? ''
    const path = sourceFile?.path || (saveTarget === 'country' ? selected?.definitionPath : saveTarget === 'history' ? selected?.historyPath : ideologyPath) || ''
    if (!sourceFile || !path) return
    setSaving(true)
    autoSaveState.current.saving = true
    setMessage('')
    try {
      const issues = await validateFile(path, sourceContent)
      const errors = issues.filter((issue) => issue.severity === 'error')
      if (errors.length) throw new Error(errors.map((issue) => `${issue.line}: ${issue.message}`).join('\n'))
      await saveProjectFile(root, path, sourceContent, sourceFile.hadBom, sourceFile.eol)
      if (saveTarget === 'ideologies') localStorage.removeItem(ideologyDraftKey(root, path))
      const saved: FileContent = { ...sourceFile, path, content: sourceContent, source: 'mod', readOnly: false }
      if (saveTarget === 'country') setCountryScript(saved)
      if (saveTarget === 'history') setHistoryScript(saved)
      if (saveTarget === 'ideologies') {
        setIdeologyScript(saved)
        setIdeologySavedContent(sourceContent)
      }
      setDirtyScript(false)
      setMessage(t('countries.saved'))
    } catch (cause) {
      setMessage(String(cause))
    } finally {
      autoSaveState.current.saving = false
      setSaving(false)
    }
  }

  async function saveIdeologyValues() {
    if (!historyScript || !selected) return
    for (const item of ideologyValues) {
      const value = Number(item.value)
      if (!Number.isFinite(value) || value < 0 || value > 100) {
        setMessage(t('countries.invalidPopularity', { ideology: item.id }))
        return
      }
    }
    const path = selected.historyPath || `history/countries/${selected.tag}.txt`
    const updated = updatePolitics(historyScript.content, ideologyValues, ruling)
    await saveScript(updated, { ...historyScript, path }, 'history')
    setHistoryScript((current) => current ? { ...current, path, content: updated, source: 'mod', readOnly: false } : current)
  }

  function addExistingIdeology() {
    if (!ideologyToAdd || !availableIdeologies.includes(ideologyToAdd)) return
    setIdeologyValues((values) => [...values, { id: ideologyToAdd, value: '1' }])
    setIdeologyToAdd('')
  }

  async function autoInsertIdeologies(values: IdeologyValue[]) {
    if (!historyScript || !selected) return
    const path = selected.historyPath || `history/countries/${selected.tag}.txt`
    const content = updatePolitics(historyScript.content, values, ruling)
    try {
      const errors = (await validateFile(path, content)).filter((issue) => issue.severity === 'error')
      if (errors.length) throw new Error(errors.map((issue) => `${issue.line}: ${issue.message}`).join('\n'))
      await saveProjectFile(root, path, content, historyScript.hadBom, historyScript.eol)
      setHistoryScript({ ...historyScript, path, content, source: 'mod', readOnly: false })
      setMessage(t('countries.ideologyInserted'))
    } catch (cause) {
      setMessage(t('countries.ideologyInsertFailed', { msg: String(cause) }))
    }
  }

  function updateIdeologyDefinitions(content: string) {
    setIdeologyScript((file) => file ? { ...file, content } : file)
    if (ideologyPath) {
      try { localStorage.setItem(ideologyDraftKey(root, ideologyPath), content) } catch { /* ignore storage quota errors */ }
    }
    setDirtyScript(true)
    const ids = ideologyGroupIds(content)
    if (ids.length === 0) return
    const newIds = ids.filter((id) => !knownIdeologyIds.includes(id))
    setKnownIdeologyIds((current) => [...new Set([...current, ...ids])])
    if (newIds.length === 0) return
    const additions = newIds.map((id) => ({ id, value: '1' }))
    const existing = new Set(ideologyValues.map((item) => item.id))
    const fresh = additions.filter((item) => !existing.has(item.id))
    if (fresh.length) {
      const merged = [...ideologyValues, ...fresh]
      setIdeologyValues(merged)
      void autoInsertIdeologies(merged)
    }
  }

  function handleColorMouseMove(event: MouseEvent<HTMLDivElement>, view: EditorView | null, targetKind: HoveredColor['target']) {
    const target = event.target as HTMLElement
    if (target.closest('.ideology-color-popover')) {
      cancelColorHide()
      return
    }
    if (!view || !target.closest('.cm-editor')) { scheduleColorHide(); return }
    cancelColorHide()
    const position = view.posAtCoords({ x: event.clientX, y: event.clientY })
    if (position === null) { scheduleColorHide(); return }
    const line = view.state.doc.lineAt(position)
    const match = rgbPattern.exec(line.text)
    const offset = position - line.from
    const spans = match ? [
      [match.index + match[1].length, match[2].length],
      [match.index + match[1].length + match[2].length + match[3].length, match[4].length],
      [match.index + match[1].length + match[2].length + match[3].length + match[4].length + match[5].length, match[6].length],
    ] : []
    if (!match || !spans.some(([start, length]) => offset >= start && offset < start + length)) {
      scheduleColorHide()
      return
    }
    const rgb = rgbAtLine(line.text)
    setHoveredColor(rgb ? { line: line.number, rgb, target: targetKind, x: event.clientX, y: event.clientY } : null)
  }

  function cancelColorHide() {
    if (colorHideTimer.current !== null) {
      window.clearTimeout(colorHideTimer.current)
      colorHideTimer.current = null
    }
  }

  function scheduleColorHide() {
    cancelColorHide()
    colorHideTimer.current = window.setTimeout(() => {
      const activeColorPicker = document.activeElement?.closest('.ideology-color-popover')
      if (activeColorPicker) {
        colorHideTimer.current = null
        return
      }
      setHoveredColor(null)
      colorHideTimer.current = null
    }, 220)
  }

  function changeHoveredColor(hex: string) {
    if (!hoveredColor) return
    const targetFile = hoveredColor.target === 'ideologies' ? ideologyScript : scriptTab === 'country' ? countryScript : null
    if (!targetFile) return
    const values = [1, 3, 5].map((offset) => Number.parseInt(hex.slice(offset, offset + 2), 16))
    const lines = targetFile.content.split('\n')
    const index = hoveredColor.line - 1
    const line = lines[index]
    if (!line) return
    lines[index] = line.replace(rgbPattern, (_full, prefix: string, _red: string, redGap: string, _green: string, greenGap: string, _blue: string, suffix: string) =>
      `${prefix}${values[0]}${redGap}${values[1]}${greenGap}${values[2]}${suffix}`,
    )
    const content = lines.join('\n')
    if (hoveredColor.target === 'ideologies') {
      setIdeologyScript({ ...targetFile, content })
      try { localStorage.setItem(ideologyDraftKey(root, targetFile.path), content) } catch { /* ignore storage quota errors */ }
    } else {
      setCountryScript({ ...targetFile, content })
    }
    setHoveredColor(null)
    cancelColorHide()
    setDirtyScript(true)
  }

  function renderColorToolbar(target: HoveredColor['target']) {
    const color = hoveredColor?.target === target ? hoveredColor : null
    if (!color) return null
    const left = Math.min(color.x + 12, window.innerWidth - 230)
    const top = Math.max(8, color.y - 48)
    return <div className="ideology-color-popover" style={{ left, top }} onMouseEnter={cancelColorHide} onMouseLeave={scheduleColorHide}>
        <span className="ideology-color-swatch" style={{ backgroundColor: colorHex(color.rgb) }} />
        <code>RGB {color.rgb.join(' ')}</code>
        <span className="spacer" />
        <label className="ideology-color-picker" title={t('countries.pickColor')}>
          <span>{t('countries.pickColor')}</span>
          <input type="color" value={colorHex(color.rgb)} onFocus={cancelColorHide} onBlur={scheduleColorHide} onChange={(event) => changeHoveredColor(event.target.value)} aria-label={t('countries.pickColor')} />
        </label>
    </div>
  }

  function beginNameEdit() {
    setNameMessage('')
    setNameDialog({ stage: 'choose' })
  }

  async function saveCountryName() {
    if (!selected || nameDialog?.stage !== 'edit') return
    const { language, value } = nameDialog
    const path = language === 'english' ? selected.englishLocPath : selected.russianLocPath
    const header = language === 'english' ? 'l_english:' : 'l_russian:'
    setSavingName(true)
    setNameMessage('')
    try {
      const file = await readProjectFile(root, baseGame, path, dependencyRoots).catch(() => ({
        path,
        source: 'mod' as const,
        content: `${header}\n`,
        hadBom: false,
        eol: 'crlf' as const,
        readOnly: false,
      }))
      const content = editCountryNameLocalization(file.content, selected.tag, language, value.trim())
      const errors = (await validateFile(path, content)).filter((issue) => issue.severity === 'error')
      if (errors.length) throw new Error(errors.map((issue) => `${issue.line}: ${issue.message}`).join('\n'))
      await saveProjectFile(root, path, content, file.hadBom, file.eol)
      setCountries((items) => items.map((country) => country.tag !== selected.tag ? country : {
        ...country,
        name: language === (i18n.language === 'en' ? 'english' : 'russian') ? value.trim() : country.name,
        englishName: language === 'english' ? value.trim() : country.englishName,
        russianName: language === 'russian' ? value.trim() : country.russianName,
      }))
      setNameDialog(null)
      setNameMessage(t('countries.nameSaved'))
    } catch (cause) {
      setNameMessage(t('countries.nameSaveFailed', { msg: String(cause) }))
    } finally {
      setSavingName(false)
    }
  }

  async function openFlagPicker() {
    if (!selected) return
    setFlagPickerOpen(true)
    setFlagAssetsLoading(true)
    setFlagError('')
    setFlagNotice('')
    setFlagSearch('')
    try {
      const [rootPath, entries] = await Promise.all([assetsRoot(), listAssets()])
      const images = entries.filter((entry) => !entry.isDir && isImageName(entry.name))
      setFlagAssetsRoot(rootPath)
      setFlagAssets(images)
      const remembered = storedFlagSource(root, selected.tag)
      setFlagAssetPath(images.find((entry) => entry.relPath === remembered)?.relPath ?? images[0]?.relPath ?? '')
    } catch (cause) {
      setFlagError(String(cause))
    } finally {
      setFlagAssetsLoading(false)
    }
  }

  async function openIdeologyFlagDialog() {
    if (!selected) return
    setFlagPickerOpen(false)
    setIdeologyFlagDialogOpen(true)
    setFlagAssetsLoading(true)
    setFlagError('')
    setFlagNotice('')
    setFlagSearch('')
    try {
      const [rootPath, assets, foundFlagVariants] = await Promise.all([
        assetsRoot(),
        listAssets(),
        countryFlagIdeologies(root, selected.tag, dependencyRoots),
      ])
      const images = assets.filter((entry) => !entry.isDir && isImageName(entry.name))
      const definedIdeologies = [...defaultIdeologies, ...knownIdeologyIds, ...ideologyValues.map((item) => item.id)]
      const definedSet = new Set(definedIdeologies.map((id) => id.toLowerCase()))
      const detected = foundFlagVariants.filter((id) => definedSet.has(id.toLowerCase()))
      const ids = [...new Set([
        ...definedIdeologies,
        ...detected,
      ])].sort((a, b) => a.localeCompare(b))
      const stored = storedIdeologyFlagSources(root, selected.tag)
      const availableSource = (source?: string | null) => images.find((asset) => asset.relPath === source)?.relPath
      const common = availableSource(storedFlagSource(root, selected.tag)) ??
        Object.values(stored).map(availableSource).find(Boolean) ?? images[0]?.relPath ?? ''
      const assignments = Object.fromEntries(ids.map((id) => [id, availableSource(stored[id]) ?? common])) as Record<string, string>
      setFlagAssetsRoot(rootPath)
      setFlagAssets(images)
      setFlagAssetPath(common)
      setFlagPreviewPath(common)
      setFlagIdeologies(ids)
      setDiscoveredFlagIdeologies(detected)
      setIdeologyFlagAssignments(assignments)
      setFlagSaveProgress(0)
    } catch (cause) {
      setFlagError(String(cause))
    } finally {
      setFlagAssetsLoading(false)
    }
  }

  function applyAssetToAllIdeologies() {
    if (!flagAssetPath) return
    setIdeologyFlagAssignments(Object.fromEntries(flagIdeologies.map((id) => [id, flagAssetPath])))
  }

  async function saveIdeologyFlagSet() {
    if (!selected || flagSaving) return
    const assignments = flagIdeologies
      .map((ideology) => ({ ideology, relative: ideologyFlagAssignments[ideology] }))
    if (!assignments.length || assignments.some((item) => !item.relative)) {
      setFlagError(t('countries.noFlagAssignments'))
      return
    }

    setFlagSaving(true)
    setFlagError('')
    setFlagSaveProgress(0)
    let written = 0
    let backups = 0
    let completed = 0
    const warnings: string[] = []
    try {
      for (const [index, item] of assignments.entries()) {
        const report = await convertIdeologyFlag(root, item.relative, selected.tag, item.ideology)
        written += report.written.length
        backups += report.backups.length
        warnings.push(...report.warnings)
        completed = index + 1
        setFlagSaveProgress(completed)
      }
      saveIdeologyFlagSources(root, selected.tag, Object.fromEntries(assignments.map((item) => [item.ideology, item.relative])))
      const currentSource = ideologyFlagAssignments[ruling]
      if (currentSource) saveFlagSource(root, selected.tag, currentSource)
      setUseExportedFlagPreview(false)
      setFlagVersion((version) => version + 1)
      setFlagNotice(t('countries.ideologyFlagsSaved', { count: assignments.length, files: written, backups }))
      if (warnings.length) setFlagError(warnings.join('\n'))
      setIdeologyFlagDialogOpen(false)
    } catch (cause) {
      setFlagError(t('countries.ideologyFlagsSaveFailed', { progress: completed, total: assignments.length, msg: String(cause) }))
    } finally {
      setFlagSaving(false)
    }
  }

  function scrollFlagIdeologies(direction: -1 | 1) {
    ideologyFlagRowsRef.current?.scrollBy({ top: direction * 260, behavior: 'smooth' })
  }

  async function openAssetLibrary() {
    try {
      await openAssetsDirectory()
    } catch (cause) {
      setFlagError(String(cause))
    }
  }

  async function applyFlagAsset() {
    if (!selected || !flagAssetPath || flagSaving) return
    setFlagSaving(true)
    setFlagError('')
    try {
      const report = await convertFlag(root, flagAssetPath, selected.tag)
      saveFlagSource(root, selected.tag, flagAssetPath)
      setUseExportedFlagPreview(false)
      setFlagSource(flagAssetPath)
      setFlagVersion((version) => version + 1)
      setFlagPickerOpen(false)
      if (report.warnings.length) setFlagError(report.warnings.join('\n'))
      setFlagNotice(t('countries.flagSaved', { tag: selected.tag, count: report.written.length, backups: report.backups.length }))
    } catch (cause) {
      setFlagError(String(cause))
    } finally {
      setFlagSaving(false)
    }
  }

  function previewExportedFlag() {
    if (!selected) return
    setUseExportedFlagPreview(true)
    setFlagSource(null)
    setFlagVersion((version) => version + 1)
  }

  function chooseCountry(tag: string) {
    if (tag === selectedTag) return
    if (dirtyScript && !window.confirm(t('countries.discardChanges'))) return
    setSelectedTag(tag)
    setUseExportedFlagPreview(false)
    setFlagNotice('')
    setFlagError('')
    setTab('politics')
    setScriptTab('country')
  }

  if (!isTauri) {
    return <section className="panel"><h1>{t('countries.title')}</h1><div className="notice">{t('countries.desktopOnly')}</div></section>
  }

  return (
    <div className="country-workspace">
      <header className="country-topbar">
        <div className="brand-mark">MF</div>
        <div className="country-title"><h1>{t('countries.title')}</h1><span className="muted small">{selected ? `${selected.tag} · ${selected.name}` : t('countries.loading')}</span></div>
        <span className="spacer" />
        <button className="btn" onClick={() => void loadCountries()} disabled={loading}>{t('countries.refresh')}</button>
        <button className="btn" onClick={onExit}>{t('countries.exit')}</button>
      </header>
      <div className="country-layout">
        <aside className="country-list-panel">
          <section className="country-profile">
            <div className="country-flag-frame">
              {flagUrl ? <img className="country-flag-image" src={flagUrl} alt={t('countries.flagAlt', { tag: selected?.tag ?? '' })} /> : <div className="country-flag-placeholder">{selected?.tag ?? 'MF'}</div>}
            </div>
            <button className="country-profile-name" onClick={beginNameEdit} disabled={!selected} title={t('countries.editName')}>
              <span>{selected?.name ?? ''}</span>
              <small>{t('countries.editName')}</small>
            </button>
            <div className="country-flag-actions">
              <button className="btn small country-flag-change" onClick={() => void openFlagPicker()} disabled={!selected || flagSaving}>{t('countries.chooseFlag')}</button>
              <button className="btn small" onClick={() => void openIdeologyFlagDialog()} disabled={!selected || flagSaving}>{t('countries.ideologyFlags')}</button>
            </div>
            {flagSource && <small className="country-flag-source" title={flagSource}>{t('countries.flagSource')}</small>}
            {flagNotice && <small className="country-flag-notice">{flagNotice}</small>}
          </section>
          <div className="country-list-scroll">
            {loading ? <div className="muted small country-empty">{t('common.loading')}</div> : filteredCountries.map((country) => (
              <button key={country.tag} className={`country-list-item ${selectedTag === country.tag ? 'active' : ''}`} onClick={() => chooseCountry(country.tag)}>
                <span className="country-tag">{country.tag}</span><span className="country-name">{country.name}</span>
              </button>
            ))}
            {!loading && filteredCountries.length === 0 && <div className="muted small country-empty">{loadError || t('countries.noCountries')}</div>}
          </div>
          <input className="input country-search" value={filter} onChange={(event) => setFilter(event.target.value)} placeholder={t('countries.search')} />
        </aside>

        <main className="country-editor">
          {selected ? <>
            <div className="country-editor-head">
              <div><h2>{selected.name}</h2><div className="muted small mono">{selected.tag}</div></div>
              <div className="country-tabs">
                {(['politics', 'scripts', 'ideologies'] as const).map((item) => <button key={item} className={tab === item ? 'active' : ''} onClick={() => { setTab(item); setDirtyScript(false) }}>{t(`countries.tabs.${item}`)}</button>)}
              </div>
            </div>

            {tab === 'politics' && <section className="country-card">
              <div className="country-card-head"><div><h3>{t('countries.politicalSetup')}</h3><p className="muted small">{t('countries.ideologyHint')}</p></div><button className="btn primary" onClick={() => void saveIdeologyValues()} disabled={saving || !historyScript}>{saving ? t('common.searching') : t('countries.savePolitics')}</button></div>
              <label className="country-field"><span>{t('countries.rulingParty')}</span><select className="input" value={ruling} onChange={(event) => setRuling(event.target.value)}><option value={ruling}>{ruling}</option>{ideologyValues.filter((item) => item.id !== ruling).map((item) => <option key={item.id} value={item.id}>{item.id}</option>)}</select></label>
              <div className="ideology-grid">
                {ideologyValues.map((item) => <label className="ideology-row" key={item.id}><span>{item.id}</span><div className="ideology-input-wrap"><input className="input" type="number" min="0" max="100" step="0.1" value={item.value} onChange={(event) => setIdeologyValues((values) => values.map((value) => value.id === item.id ? { ...value, value: event.target.value } : value))} /><span>%</span></div></label>)}
              </div>
              {availableIdeologies.length > 0 && <div className="ideology-add-row">
                <select className="input" value={ideologyToAdd} onChange={(event) => setIdeologyToAdd(event.target.value)}>
                  <option value="">{t('countries.selectIdeology')}</option>
                  {availableIdeologies.map((id) => <option key={id} value={id}>{id}</option>)}
                </select>
                <button className="btn" onClick={addExistingIdeology} disabled={!ideologyToAdd}>{t('countries.addIdeology')}</button>
              </div>}
              {message && <div className={message.startsWith('Error:') ? 'notice error' : 'notice'}>{message}</div>}
              <p className="muted small">{historyScript?.source === 'base' ? t('countries.baseCopyHint') : t('countries.historyPath', { path: historyScript?.path ?? '' })}</p>
            </section>}

            {tab === 'scripts' && <section className="country-card country-code-card">
              <div className="country-script-tabs">
                {(['country', 'history'] as const).map((item) => <button key={item} className={scriptTab === item ? 'active' : ''} onClick={() => { setScriptTab(item); setDirtyScript(false) }}>{t(`countries.scripts.${item}`)}</button>)}
              </div>
              <div className="muted small mono">{activeScriptPath || t('countries.scriptMissing')}</div>
              {currentScript ? scriptTab === 'country' ? <div className="ideology-code-wrap" onMouseMove={(event) => handleColorMouseMove(event, scriptEditorView, 'script')} onMouseLeave={scheduleColorHide}>
                {renderColorToolbar('script')}
                <CodeMirror value={currentScript.content} height="min(68vh, 720px)" theme="none" extensions={pdxExtensions} onCreateEditor={(view) => setScriptEditorView(view)} onChange={(content) => { setCurrentScript((file) => file ? { ...file, content } : file); setDirtyScript(true) }} />
              </div> : <CodeMirror value={currentScript.content} height="min(68vh, 720px)" theme="none" extensions={pdxExtensions} onChange={(content) => { setCurrentScript((file) => file ? { ...file, content } : file); setDirtyScript(true) }} /> : <div className="muted country-empty">{t('countries.scriptMissing')}</div>}
              <div className="country-save-row"><span className="muted small">{dirtyScript ? t('countries.unsaved') : ''}</span><button className="btn primary" disabled={!currentScript || !dirtyScript || saving} onClick={() => void saveScript()}>{saving ? t('common.searching') : t('countries.save')}</button></div>
            </section>}

            {tab === 'ideologies' && <section className="country-card country-code-card">
              <div className="country-card-head"><div><h3>{t('countries.ideologyDefinitions')}</h3><p className="muted small">{t('countries.ideologyDefinitionsHint')}</p></div></div>
              <select className="input ideology-file-select" value={ideologyPath} onChange={(event) => { setIdeologyPath(event.target.value); setDirtyScript(false) }}>
                {ideologyPaths.map((path) => <option key={path} value={path}>{path}</option>)}
              </select>
              <div className="muted small mono">{ideologyPath}</div>
              {ideologyScript ? <div className="ideology-code-wrap" onMouseMove={(event) => handleColorMouseMove(event, ideologyEditorView, 'ideologies')} onMouseLeave={scheduleColorHide}>
                {renderColorToolbar('ideologies')}
                <CodeMirror value={ideologyScript.content} height="min(66vh, 700px)" theme="none" extensions={pdxExtensions} onCreateEditor={(view) => setIdeologyEditorView(view)} onChange={updateIdeologyDefinitions} />
              </div> : <div className="muted country-empty">{t('countries.ideologiesMissing')}</div>}
              {message && <div className={message.includes('failed') || message.includes('ошиб') ? 'notice error' : 'notice'}>{message}</div>}
              <div className="country-save-row"><span className="muted small">{ideologyScript && ideologyScript.content !== ideologySavedContent ? t('countries.unsaved') : ''}</span><button className="btn primary" disabled={!ideologyScript || ideologyScript.content === ideologySavedContent || saving} onClick={() => void saveScript(ideologyScript?.content, ideologyScript, 'ideologies')}>{saving ? t('common.searching') : t('countries.save')}</button></div>
            </section>}
          </> : <div className="country-empty muted">{loading ? t('common.loading') : loadError || t('countries.noCountries')}</div>}
        </main>
      </div>
      {nameDialog && selected && <div className="country-name-modal-backdrop" onClick={() => !savingName && setNameDialog(null)}>
        <section className="country-name-modal" onClick={(event) => event.stopPropagation()}>
          <h2>{t('countries.editNameTitle', { tag: selected.tag })}</h2>
          {nameDialog.stage === 'choose' ? <>
            <p className="muted">{t('countries.chooseNameLanguage')}</p>
            <div className="country-name-languages">
              <button className="btn" onClick={() => setNameDialog({ stage: 'edit', language: 'russian', value: selected.russianName })}>{t('countries.languageRussian')}</button>
              <button className="btn" onClick={() => setNameDialog({ stage: 'edit', language: 'english', value: selected.englishName })}>{t('countries.languageEnglish')}</button>
            </div>
          </> : <form onSubmit={(event) => { event.preventDefault(); void saveCountryName() }}>
            <label className="country-name-label">{nameDialog.language === 'english' ? t('countries.languageEnglish') : t('countries.languageRussian')}
              <input autoFocus className="input" value={nameDialog.value} onChange={(event) => setNameDialog({ ...nameDialog, value: event.target.value })} />
            </label>
            {nameMessage && <div className="notice error">{nameMessage}</div>}
            <div className="country-name-actions">
              <button className="btn" type="button" onClick={() => setNameDialog({ stage: 'choose' })} disabled={savingName}>{t('countries.back')}</button>
              <span className="spacer" />
              <button className="btn" type="button" onClick={() => setNameDialog(null)} disabled={savingName}>{t('map.cancel')}</button>
              <button className="btn primary" type="submit" disabled={savingName || !nameDialog.value.trim()}>{savingName ? t('common.searching') : t('countries.saveName')}</button>
            </div>
          </form>}
        </section>
      </div>}
      {flagPickerOpen && selected && <div className="country-name-modal-backdrop" onClick={() => !flagSaving && setFlagPickerOpen(false)}>
        <section className="country-flag-dialog" onClick={(event) => event.stopPropagation()}>
          <header className="country-flag-dialog-head">
            <div><h2>{t('countries.chooseFlagTitle', { tag: selected.tag })}</h2><p className="muted small">{t('countries.flagPickerHint')}</p></div>
            <button className="icon-btn" onClick={() => !flagSaving && setFlagPickerOpen(false)} disabled={flagSaving}>×</button>
          </header>
          {flagError && <div className="notice error">{flagError}</div>}
          <div className="country-flag-picker-layout">
            <div className="country-flag-asset-list">
              <input className="input" value={flagSearch} onChange={(event) => setFlagSearch(event.target.value)} placeholder={t('countries.searchFlagAssets')} />
              <div className="country-flag-asset-scroll">
                {flagAssetsLoading ? <div className="muted small country-empty">{t('common.loading')}</div> : filteredFlagAssets.length ? filteredFlagAssets.map((asset) => (
                  <button key={asset.relPath} className={`country-flag-asset ${flagAssetPath === asset.relPath ? 'active' : ''}`} onClick={() => { setFlagError(''); setFlagAssetPath(asset.relPath) }}>
                    <span className="country-flag-asset-name">{asset.name}</span><span className="muted small mono">{asset.relPath}</span>
                  </button>
                )) : <div className="muted small country-empty">{t('countries.noFlagAssets')}</div>}
              </div>
            </div>
            <aside className="country-flag-asset-preview">
              <div className="country-flag-preview-large">
                {flagAssetPreview ? <img src={flagAssetPreview} alt={t('countries.flagAssetAlt')} /> : <span className="muted small">{t('assets.thumbLoading')}</span>}
              </div>
              <div className="muted small mono country-flag-asset-path">{flagAssetPath || flagAssetsRoot}</div>
              <p className="muted small">{t('countries.flagExportHint')}</p>
              <button className="btn small" onClick={previewExportedFlag} disabled={flagSaving || !selected}>{t('countries.previewExportedFlag')}</button>
            </aside>
          </div>
          <footer className="country-flag-dialog-actions">
            <span className="muted small">{flagAssetsRoot}</span>
            <button className="btn" onClick={() => void openAssetLibrary()} disabled={flagSaving}>{t('countries.manageAssets')}</button>
            <button className="btn" onClick={() => setFlagPickerOpen(false)} disabled={flagSaving}>{t('assets.cancel')}</button>
            <button className="btn primary" onClick={() => void applyFlagAsset()} disabled={!flagAssetPath || flagAssetsLoading || flagSaving}>{flagSaving ? t('countries.savingFlag') : t('countries.applyFlag')}</button>
          </footer>
        </section>
      </div>}
      {ideologyFlagDialogOpen && selected && <div className="country-name-modal-backdrop country-flag-sheet-backdrop" onClick={() => !flagSaving && setIdeologyFlagDialogOpen(false)}>
        <section className="country-flag-dialog country-ideology-flag-sheet" onClick={(event) => event.stopPropagation()}>
          <header className="country-flag-dialog-head">
            <div>
              <h2>{t('countries.ideologyFlagsTitle', { tag: selected.tag })}</h2>
              <p className="muted small">{t('countries.ideologyFlagsHint', { count: discoveredFlagIdeologies.length })}</p>
            </div>
            <button className="icon-btn" onClick={() => !flagSaving && setIdeologyFlagDialogOpen(false)} disabled={flagSaving}>×</button>
          </header>
          {flagError && <div className="notice error">{flagError}</div>}
          <div className="country-ideology-flag-toolbar">
            <label className="country-ideology-flag-default">
              <span className="muted small">{t('countries.defaultFlagAsset')}</span>
              <select className="input" value={flagAssetPath} onChange={(event) => { setFlagAssetPath(event.target.value); setFlagPreviewPath(event.target.value) }} disabled={flagAssetsLoading || flagAssets.length === 0}>
                {flagAssets.map((asset) => <option key={asset.relPath} value={asset.relPath}>{asset.relPath}</option>)}
              </select>
            </label>
            <button className="btn small" onClick={applyAssetToAllIdeologies} disabled={!flagAssetPath || flagSaving}>{t('countries.applyFlagToAll')}</button>
            <span className="spacer" />
            <input className="input" value={flagSearch} onChange={(event) => setFlagSearch(event.target.value)} placeholder={t('countries.searchFlagAssets')} />
            {flagAssetPreview && <img className="country-ideology-flag-preview" src={flagAssetPreview} alt={t('countries.flagAssetAlt')} title={flagPreviewPath} />}
            <button className="btn small ideology-flag-scroll" onClick={() => scrollFlagIdeologies(-1)} aria-label={t('countries.scrollFlagsUp')} title={t('countries.scrollFlagsUp')}>▲</button>
            <button className="btn small ideology-flag-scroll" onClick={() => scrollFlagIdeologies(1)} aria-label={t('countries.scrollFlagsDown')} title={t('countries.scrollFlagsDown')}>▼</button>
          </div>
          <div className="country-ideology-flag-rows" ref={ideologyFlagRowsRef}>
            {flagAssetsLoading ? <div className="muted country-empty">{t('common.loading')}</div> : flagIdeologies.map((ideology) => (
              <label className="country-ideology-flag-row" key={ideology}>
                <span>{ideology}{ideology === ruling && <small>{t('countries.currentIdeology')}</small>}</span>
                <select className="input" value={ideologyFlagAssignments[ideology] ?? ''} onChange={(event) => { setIdeologyFlagAssignments((items) => ({ ...items, [ideology]: event.target.value })); setFlagPreviewPath(event.target.value) }}>
                  {ideologyFlagAssignments[ideology] && !filteredFlagAssets.some((asset) => asset.relPath === ideologyFlagAssignments[ideology]) && <option value={ideologyFlagAssignments[ideology]}>{ideologyFlagAssignments[ideology]}</option>}
                  {filteredFlagAssets.map((asset) => <option key={asset.relPath} value={asset.relPath}>{asset.relPath}</option>)}
                </select>
              </label>
            ))}
            {!flagAssetsLoading && flagAssets.length === 0 && <div className="country-flag-empty-assets">
              <p className="muted">{t('countries.noFlagAssets')}</p>
              <button className="btn" onClick={() => void openAssetLibrary()}>{t('countries.manageAssets')}</button>
            </div>}
          </div>
          <footer className="country-flag-dialog-actions">
            <span className="muted small">{flagSaving ? t('countries.flagSetProgress', { done: flagSaveProgress, total: Object.values(ideologyFlagAssignments).filter(Boolean).length }) : `${flagIdeologies.length} · ${flagAssetsRoot}`}</span>
            <button className="btn" onClick={() => !flagSaving && setIdeologyFlagDialogOpen(false)} disabled={flagSaving}>{t('assets.cancel')}</button>
            <button className="btn primary" onClick={() => void saveIdeologyFlagSet()} disabled={flagSaving || flagAssetsLoading || flagAssets.length === 0 || !ideologyFlagSetComplete}>{flagSaving ? t('countries.savingFlag') : t('countries.applyIdeologyFlags')}</button>
          </footer>
        </section>
      </div>}
    </div>
  )
}

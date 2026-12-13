import type {
  AssetEntry,
  Diagnostic,
  FileContent,
  FileEntry,
  FlagReport,
  FocusEdit,
  FocusLoc,
  FocusTree,
  MapMeta,
  MapMode,
  MapState,
  ProjectInfo,
  PluginCatalog,
  SaveOutcome,
  SaveStatesResult,
  StateEdit,
} from './types'

export const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

export async function listPlugins(): Promise<PluginCatalog> {
  if (!isTauri) return { directory: 'AppData/HOI4 ModForge/plugins', plugins: [], issues: [] }
  return invoke<PluginCatalog>('list_plugins')
}

export async function openPluginsDirectory(): Promise<void> {
  if (!isTauri) return
  return invoke<void>('open_plugins_directory')
}

async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke: tauriInvoke } = await import('@tauri-apps/api/core')
  return tauriInvoke<T>(command, args)
}

export async function detectBaseGame(): Promise<string | null> {
  if (!isTauri) return null
  return invoke<string | null>('detect_base_game')
}

export async function checkBaseGame(path: string): Promise<boolean | null> {
  if (!isTauri || !path) return null
  return invoke<boolean>('check_base_game', { path })
}

export async function scanProject(path: string, baseGame: string | null): Promise<ProjectInfo> {
  if (!isTauri) return demoProject
  return invoke<ProjectInfo>('scan_project', { path, baseGame })
}

export async function pickDirectory(title: string): Promise<string | null> {
  if (!isTauri) return null
  const { open } = await import('@tauri-apps/plugin-dialog')
  const result = await open({ directory: true, multiple: false, title })
  return typeof result === 'string' ? result : null
}

export async function pickProjectTextFile(root: string): Promise<string | null> {
  if (!isTauri) return null
  const { open } = await import('@tauri-apps/plugin-dialog')
  const selected = await open({
    directory: false,
    multiple: false,
    defaultPath: root,
    filters: [{ name: 'Mod text files', extensions: ['txt', 'yml', 'yaml', 'csv', 'gfx', 'gui', 'mod', 'json', 'lua', 'ini', 'map', 'asset'] }],
  })
  if (typeof selected !== 'string') return null

  const normalize = (path: string) => path.replace(/\\/g, '/').replace(/\/+$/, '')
  const normalizedRoot = normalize(root)
  const normalizedFile = normalize(selected)
  const prefix = `${normalizedRoot.toLowerCase()}/`
  if (!normalizedFile.toLowerCase().startsWith(prefix)) {
    throw new Error('Choose a text file inside the open mod folder')
  }
  const relative = normalizedFile.slice(normalizedRoot.length + 1)
  if (!relative || relative.split('/').some((part) => !part || part === '.' || part === '..')) {
    throw new Error('Invalid project file path')
  }
  const extension = relative.split('.').pop()?.toLowerCase() ?? ''
  if (!['txt', 'yml', 'yaml', 'csv', 'gfx', 'gui', 'mod', 'json', 'lua', 'ini', 'map', 'asset'].includes(extension)) {
    throw new Error('Choose a supported text file')
  }
  return relative
}

export async function listProjectFiles(root: string): Promise<FileEntry[]> {
  if (!isTauri) return demoFiles
  return invoke<FileEntry[]>('list_project_files', { path: root })
}

export async function readProjectFile(
  root: string,
  baseGame: string | null,
  relative: string,
  dependencyRoots: string[] = [],
): Promise<FileContent> {
  if (!isTauri) {
    const content = demoContents[relative]
    if (content === undefined) throw new Error(`File not found: ${relative}`)
    return {
      path: relative,
      source: relative.startsWith('base/') ? 'base' : 'mod',
      content,
      hadBom: relative.endsWith('.yml'),
      eol: 'crlf',
      readOnly: relative.startsWith('base/'),
    }
  }
  return invoke<FileContent>('read_project_file', {
    path: root,
    baseGame,
    relative,
    dependencyRoots,
  })
}

export async function saveProjectFile(
  root: string,
  relative: string,
  content: string,
  hadBom: boolean,
  eol: string,
): Promise<SaveOutcome> {
  if (!isTauri) throw new Error('Saving is only available in the desktop app')
  return invoke<SaveOutcome>('save_project_file', {
    path: root,
    relative,
    content,
    hadBom,
    eol,
  })
}

export async function validateFile(relative: string, content: string): Promise<Diagnostic[]> {
  if (!isTauri) return demoValidate(relative, content)
  return invoke<Diagnostic[]>('validate_file', { relative, content })
}

export async function openMap(root: string, baseGame: string | null, dependencyRoots: string[] = []): Promise<MapMeta> {
  if (!isTauri) return demoOpenMap()
  return invoke<MapMeta>('open_map', { path: root, baseGame, dependencyRoots })
}

export async function renderMap(mode: MapMode): Promise<ArrayBuffer> {
  if (!isTauri) return demoMapPng(mode)
  return toArrayBuffer(await invoke<unknown>('render_map', { mode }))
}

export async function renderProvinceIds(): Promise<ArrayBuffer> {
  if (!isTauri) return demoMapPng('ids')
  return toArrayBuffer(await invoke<unknown>('render_province_ids'))
}

export async function saveStates(
  root: string,
  baseGame: string | null,
  edits: StateEdit[],
  dependencyRoots: string[] = [],
): Promise<SaveStatesResult> {
  if (!isTauri) return demoSaveStates(edits)
  return invoke<SaveStatesResult>('save_states', { path: root, baseGame, edits, dependencyRoots })
}

export const imageExtensions = [
  'png',
  'jpg',
  'jpeg',
  'bmp',
  'gif',
  'webp',
  'tga',
  'dds',
  'ico',
]

export function isImageName(name: string): boolean {
  const ext = name.slice(name.lastIndexOf('.') + 1).toLowerCase()
  return imageExtensions.includes(ext)
}

export async function assetsRoot(): Promise<string> {
  if (!isTauri) return 'C:\\ModForge\\assets'
  return invoke<string>('assets_root')
}

export async function openAssetsDirectory(): Promise<void> {
  if (!isTauri) return
  return invoke<void>('open_assets_directory')
}

export async function listAssets(): Promise<AssetEntry[]> {
  if (!isTauri) return structuredClone(demoAssetTree)
  return invoke<AssetEntry[]>('list_assets')
}

export async function assetThumb(relative: string): Promise<ArrayBuffer> {
  if (!isTauri) return demoThumb(relative)
  return toArrayBuffer(await invoke<unknown>('asset_thumb', { relative }))
}

export async function createAssetDir(parent: string, name: string): Promise<string> {
  if (!isTauri) {
    const rel = parent ? `${parent}/${name}` : name
    if (demoAssetTree.some((entry) => entry.relPath.toLowerCase() === rel.toLowerCase())) {
      throw new Error(`'${name}' already exists`)
    }
    demoAssetTree.push({ relPath: rel, name, isDir: true, size: 0 })
    return rel
  }
  return invoke<string>('create_asset_dir', { parent, name })
}

export async function renameAsset(relative: string, name: string): Promise<string> {
  if (!isTauri) {
    const entry = demoAssetTree.find((item) => item.relPath === relative)
    if (!entry) throw new Error('Entry not found')
    const parent = relative.includes('/')
      ? relative.slice(0, relative.lastIndexOf('/'))
      : ''
    const rel = parent ? `${parent}/${name}` : name
    for (const item of demoAssetTree) {
      if (item.relPath === rel) throw new Error(`'${name}' already exists`)
      if (item.relPath === entry.relPath || item.relPath.startsWith(`${entry.relPath}/`)) {
        item.relPath = rel + item.relPath.slice(entry.relPath.length)
      }
    }
    entry.name = name
    return rel
  }
  return invoke<string>('rename_asset', { relative, name })
}

export async function deleteAsset(relative: string): Promise<void> {
  if (!isTauri) {
    demoAssetTree = demoAssetTree.filter(
      (item) => item.relPath !== relative && !item.relPath.startsWith(`${relative}/`),
    )
    return
  }
  await invoke<void>('delete_asset', { relative })
}

export async function convertFlag(
  root: string,
  relative: string,
  tag: string,
): Promise<FlagReport> {
  if (!isTauri) {
    const normalized = tag.trim().toUpperCase()
    if (!/^[A-Z0-9]{2,5}$/.test(normalized)) {
      throw new Error('Country tag may contain only A-Z and 0-9 (2-5 characters)')
    }
    return {
      tag: normalized,
      written: [
        `gfx/flags/${normalized}.tga`,
        `gfx/flags/medium/${normalized}.tga`,
        `gfx/flags/small/${normalized}.tga`,
      ],
      backups: [],
      warnings: [],
    }
  }
  return invoke<FlagReport>('convert_flag', { path: root, relative, tag })
}

export async function convertIdeologyFlag(
  root: string,
  relative: string,
  tag: string,
  ideology: string,
): Promise<FlagReport> {
  if (!isTauri) {
    const normalizedTag = tag.trim().toUpperCase()
    if (!/^[A-Z0-9]{2,5}$/.test(normalizedTag)) throw new Error('Invalid country tag')
    if (!/^[A-Za-z0-9_.-]{1,64}$/.test(ideology)) throw new Error('Invalid ideology id')
    return {
      tag: `${normalizedTag}_${ideology}`,
      written: [
        `gfx/flags/${normalizedTag}_${ideology}.tga`,
        `gfx/flags/medium/${normalizedTag}_${ideology}.tga`,
        `gfx/flags/small/${normalizedTag}_${ideology}.tga`,
      ],
      backups: [],
      warnings: [],
    }
  }
  return invoke<FlagReport>('convert_ideology_flag', { path: root, relative, tag, ideology })
}

export async function listFocusFiles(root: string, dependencyRoots: string[] = []): Promise<string[]> {
  if (!isTauri) return demoFocusFiles
  return invoke<string[]>('list_focus_files', { path: root, dependencyRoots })
}

export async function listCountryFiles(root: string, dependencyRoots: string[] = []): Promise<string[]> {
  if (!isTauri) return []
  return invoke<string[]>('list_country_files', { path: root, dependencyRoots })
}

export async function listFocusTags(root: string, dependencyRoots: string[] = []): Promise<string[]> {
  if (!isTauri) return ['GEN', 'DEM']
  return invoke<string[]>('list_focus_tags', { path: root, dependencyRoots })
}

export async function readFocusFile(root: string, relative: string, dependencyRoots: string[] = []): Promise<FocusTree> {
  if (!isTauri) return demoFocusTree
  return invoke<FocusTree>('read_focus_file', { path: root, relative, dependencyRoots })
}

export type FocusIconThumbnails = Record<string, number[] | null>

export async function focusIconThumbnails(
  root: string,
  baseGame: string | null,
  sprites: string[],
  dependencyRoots: string[] = [],
): Promise<FocusIconThumbnails> {
  if (!isTauri) return Object.fromEntries(sprites.map((sprite) => [sprite, null]))
  return invoke<FocusIconThumbnails>('focus_icon_thumbnails', { path: root, baseGame, sprites, dependencyRoots })
}

export async function countryFlagThumbnail(
  root: string,
  baseGame: string | null,
  tag: string,
  ideology: string,
  dependencyRoots: string[] = [],
): Promise<number[] | null> {
  if (!isTauri) return null
  return invoke<number[] | null>('country_flag_thumbnail', { path: root, baseGame, tag, ideology, dependencyRoots })
}

export async function countryFlagIdeologies(root: string, tag: string, dependencyRoots: string[] = []): Promise<string[]> {
  if (!isTauri) return ['democratic', 'communism', 'fascism', 'neutrality']
  return invoke<string[]>('country_flag_ideologies', { path: root, tag, dependencyRoots })
}

export async function saveFocusEdit(
  root: string,
  relative: string,
  edit: FocusEdit,
  dependencyRoots: string[] = [],
): Promise<FocusTree> {
  if (!isTauri) return demoSaveFocusEdit(edit)
  return invoke<FocusTree>('save_focus_edit', { path: root, relative, edit, dependencyRoots })
}

export async function readFocusBlock(
  root: string,
  relative: string,
  focusId: string,
  dependencyRoots: string[] = [],
): Promise<string> {
  if (!isTauri) {
    const focus = demoFocusTree.focuses.find((f) => f.id === focusId)
    if (!focus) throw new Error(`Focus '${focusId}' was not found`)
    const lines = [
      '\tfocus = {',
      `\t\tid = ${focus.id}`,
    ]
    if (focus.icon) lines.push(`\t\ticon = ${focus.icon}`)
    lines.push(`\t\tx = ${focus.x}`, `\t\ty = ${focus.y}`, `\t\tcost = ${focus.cost}`)
    if (focus.prerequisite.length > 0) {
      lines.push('\t\tprerequisite = {')
      for (const pid of focus.prerequisite) lines.push(`\t\t\tfocus = ${pid}`)
      lines.push('\t\t}')
    }
    lines.push('\t}')
    return lines.join('\n')
  }
  return invoke<string>('read_focus_block', { path: root, relative, focusId, dependencyRoots })
}

export async function readFocusLoc(
  root: string,
  baseGame: string | null,
  focusId: string,
  dependencyRoots: string[] = [],
): Promise<FocusLoc> {
  if (!isTauri) {
    const focus = demoFocusTree.focuses.find((f) => f.id === focusId)
    if (!focus) return {}
    return {
      title: focus.id.replace(/^[A-Z0-9]+_/, '').replace(/_/g, ' '),
      desc: 'Demo focus description',
    }
  }
  return invoke<FocusLoc>('read_focus_loc', { path: root, baseGame, focusId, dependencyRoots })
}

export async function addFocusBlock(
  root: string,
  relative: string,
  content: string,
  dependencyRoots: string[] = [],
): Promise<FocusTree> {
  if (!isTauri) {
    const id = /(?:^|\n)\s*id\s*=\s*([A-Za-z_][A-Za-z0-9_]*)/.exec(content)?.[1]
    if (!id) throw new Error('Focus block must contain `id = ...`')
    if (demoFocusTree.focuses.some((f) => f.id === id)) {
      throw new Error(`Focus '${id}' already exists`)
    }
    return structuredClone(demoFocusTree)
  }
  return invoke<FocusTree>('add_focus_block', { path: root, relative, content, dependencyRoots })
}

export async function saveFocusBlock(
  root: string,
  relative: string,
  focusId: string,
  content: string,
  dependencyRoots: string[] = [],
): Promise<FocusTree> {
  if (!isTauri) {
    if (!content.includes(`id = ${focusId}`)) {
      throw new Error(`Focus block must keep id = ${focusId}`)
    }
    return structuredClone(demoFocusTree)
  }
  return invoke<FocusTree>('save_focus_block', {
    path: root,
    relative,
    focusId,
    content,
    dependencyRoots,
  })
}

function demoSaveFocusEdit(edit: FocusEdit): FocusTree {
  const tree = structuredClone(demoFocusTree)
  if (edit.action === 'delete') {
    tree.focuses = tree.focuses.filter((f) => f.id !== edit.id)
    for (const f of tree.focuses) {
      f.prerequisite = f.prerequisite.filter((id) => id !== edit.id)
      f.mutuallyExclusive = f.mutuallyExclusive.filter((id) => id !== edit.id)
    }
  } else if (edit.action === 'add') {
    if (tree.focuses.some((f) => f.id === edit.id)) {
      throw new Error(`Focus '${edit.id}' already exists`)
    }
    tree.focuses.push({
      id: edit.id,
      icon: edit.icon || null,
      x: edit.x ?? 0,
      y: edit.y ?? 0,
      cost: edit.cost ?? 10,
      prerequisite: edit.prerequisite ?? [],
      mutuallyExclusive: edit.mutuallyExclusive ?? [],
      completionReward: { raw: [] },
    })
  } else {
    const focus = tree.focuses.find((f) => f.id === edit.id)
    if (!focus) throw new Error(`Focus '${edit.id}' was not found`)
    if (edit.x != null) focus.x = edit.x
    if (edit.y != null) focus.y = edit.y
    if (edit.cost != null) focus.cost = edit.cost
    if (edit.icon !== undefined && edit.icon !== null) {
      focus.icon = edit.icon || null
    }
    if (edit.prerequisite) focus.prerequisite = edit.prerequisite
    if (edit.mutuallyExclusive) focus.mutuallyExclusive = edit.mutuallyExclusive
  }
  return tree
}

const demoFocusFiles = ['common/national_focus/demo.txt']

const demoFocusTree: FocusTree = {
  country: {
    factor: 0,
    modifier: { add: 10, tag: 'TAG' },
  },
  focuses: [
    {
      id: 'DEM_rebuild_the_nation',
      icon: 'GFX_focus_generic_industry',
      x: 0,
      y: 0,
      cost: 10,
      prerequisite: [],
      mutuallyExclusive: [],
      completionReward: {
        raw: [{ key: 'add_political_power', op: '=', value: '25' }],
      },
    },
    {
      id: 'DEM_expand_the_factory',
      icon: 'GFX_focus_generic_industry',
      x: 1,
      y: 0,
      cost: 10,
      prerequisite: ['DEM_rebuild_the_nation'],
      mutuallyExclusive: [],
      completionReward: {
        raw: [
          {
            key: '999',
            op: '=',
            value: [
              {
                key: 'add_building_construction',
                op: '=',
                value: [
                  { key: 'type', op: '=', value: 'industrial_complex' },
                  { key: 'level', op: '=', value: '1' },
                  { key: 'instant_build', op: '=', value: 'yes' },
                ],
              },
            ],
          },
        ],
      },
    },
    {
      id: 'DEM_military_industrialization',
      icon: 'GFX_focus_generic_armaments',
      x: 0,
      y: 1,
      cost: 10,
      prerequisite: ['DEM_rebuild_the_nation'],
      mutuallyExclusive: ['DEM_diplomatic_approach'],
      completionReward: {
        raw: [{ key: 'add_building_construction', op: '=', value: 'industrial_complex' }],
      },
    },
    {
      id: 'DEM_diplomatic_approach',
      icon: 'GFX_focus_generic_diplomatic',
      x: 1,
      y: 1,
      cost: 10,
      prerequisite: ['DEM_rebuild_the_nation'],
      mutuallyExclusive: ['DEM_military_industrialization'],
      completionReward: {
        raw: [{ key: 'add_political_power', op: '=', value: '50' }],
      },
    },
  ],
  filePath: 'common/national_focus/demo.txt',
}

let demoAssetTree: AssetEntry[] = [
  { relPath: 'flags', name: 'flags', isDir: true, size: 0 },
  { relPath: 'flags/demo_flag.png', name: 'demo_flag.png', isDir: false, size: 4096 },
  { relPath: 'flags/old', name: 'old', isDir: true, size: 0 },
  { relPath: 'flags/old/demo_old.png', name: 'demo_old.png', isDir: false, size: 2048 },
  { relPath: 'portraits', name: 'portraits', isDir: true, size: 0 },
  { relPath: 'portraits/demo_portrait.png', name: 'demo_portrait.png', isDir: false, size: 8192 },
  { relPath: 'README.txt', name: 'README.txt', isDir: false, size: 512 },
]

async function demoThumb(relative: string): Promise<ArrayBuffer> {
  const name = relative.slice(relative.lastIndexOf('/') + 1)
  if (!isImageName(name)) throw new Error('Preview is unavailable for this file')
  const hash = [...name].reduce((acc, ch) => (acc * 31 + ch.charCodeAt(0)) >>> 0, 7)
  const canvas = document.createElement('canvas')
  canvas.width = 320
  canvas.height = 200
  const ctx = canvas.getContext('2d')
  if (!ctx) throw new Error('Canvas is unavailable')
  const hue = hash % 360
  ctx.fillStyle = `hsl(${hue}, 45%, 45%)`
  ctx.fillRect(0, 0, 320, 200)
  ctx.fillStyle = `hsl(${(hue + 40) % 360}, 55%, 65%)`
  ctx.fillRect(0, 0, 320, 66)
  ctx.fillStyle = 'rgba(0, 0, 0, 0.35)'
  ctx.font = '16px monospace'
  ctx.fillText(name, 12, 186)
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, 'image/png'))
  if (!blob) throw new Error('Could not encode the demo preview')
  return blob.arrayBuffer()
}

function toArrayBuffer(data: unknown): ArrayBuffer {
  if (data instanceof ArrayBuffer) return data
  if (ArrayBuffer.isView(data)) {
    return data.buffer.slice(data.byteOffset, data.byteOffset + data.byteLength) as ArrayBuffer
  }
  if (Array.isArray(data)) return new Uint8Array(data).buffer
  throw new Error('Unexpected binary response from the backend')
}

const demoWidth = 800
const demoHeight = 450

type DemoRegion = {
  province: number
  state: number
  x: number
  y: number
  color: string
}

const demoRegions: DemoRegion[] = [
  { province: 1, state: 9001, x: 40, y: 30, color: '#6f9c58' },
  { province: 2, state: 9001, x: 420, y: 30, color: '#6f9c58' },
  { province: 3, state: 9002, x: 40, y: 170, color: '#3f7452' },
  { province: 4, state: 9002, x: 420, y: 170, color: '#3f7452' },
  { province: 5, state: 9003, x: 40, y: 310, color: '#b3a26a' },
  { province: 6, state: 9003, x: 420, y: 310, color: '#b3a26a' },
]

const demoOwners: Record<number, string> = { 9001: 'DEM', 9002: 'SPR', 9003: 'DEM' }
const demoOwnerColors: Record<string, string> = { DEM: '#c95f5b', SPR: '#5b86c9' }
const demoStateColors: Record<number, string> = {
  9001: '#c96a5f',
  9002: '#5f9bc9',
  9003: '#c9b45f',
}

function buildDemoMeta(): MapMeta {
  const states: MapState[] = [
    {
      id: 9001,
      name: 'DEMO_STATE_A',
      owner: 'DEM',
      controller: 'DEM',
      category: 'town',
      manpower: 120000,
      provinces: 2,
      buildings: [
        { name: 'infrastructure', level: 3 },
        { name: 'industrial_complex', level: 2 },
      ],
      victoryPoints: [{ province: 1, points: 5 }],
      resources: [{ name: 'steel', amount: 5 }, { name: 'oil', amount: 2 }],
      cores: ['DEM'],
      filePath: 'history/states/9001-demo.txt',
      fileSource: 'mod',
      bbox: [40, 30, 760, 150],
    },
    {
      id: 9002,
      name: 'DEMO_STATE_B',
      owner: 'SPR',
      controller: 'SPR',
      category: 'city',
      manpower: 340000,
      provinces: 2,
      buildings: [{ name: 'infrastructure', level: 5 }],
      victoryPoints: [],
      resources: [{ name: 'steel', amount: 3 }],
      cores: ['SPR'],
      filePath: 'history/states/9002-demo.txt',
      fileSource: 'base',
      bbox: [40, 170, 760, 290],
    },
    {
      id: 9003,
      name: 'DEMO_STATE_C',
      owner: null,
      controller: null,
      category: 'rural',
      manpower: 20000,
      provinces: 2,
      buildings: [],
      victoryPoints: [],
      resources: [],
      cores: [],
      filePath: 'history/states/9003-demo.txt',
      fileSource: 'mod',
      bbox: [40, 310, 760, 430],
    },
  ]
  const provinceStates = new Array<number>(7).fill(0)
  for (const region of demoRegions) provinceStates[region.province] = region.state
  return {
    width: demoWidth,
    height: demoHeight,
    mapSource: 'base',
    states,
    categories: ['rural', 'town', 'city', 'metropolis', 'megalopolis'],
    provinceStates,
  }
}

let demoMetaCache: MapMeta = buildDemoMeta()

function demoOpenMap(): MapMeta {
  demoMetaCache = buildDemoMeta()
  return structuredClone(demoMetaCache)
}

async function demoSaveStates(edits: StateEdit[]): Promise<SaveStatesResult> {
  const changed = new Set<string>()
  for (const edit of edits) {
    const state = demoMetaCache.states.find((item) => item.id === edit.id)
    if (!state) throw new Error(`State ${edit.id} was not found`)
    if (edit.owner !== undefined) state.owner = edit.owner || null
    if (edit.controller !== undefined) state.controller = edit.controller || null
    if (edit.manpower !== undefined) state.manpower = edit.manpower ?? 0
    if (edit.category !== undefined) state.category = edit.category || null
    if (edit.buildings) state.buildings = edit.buildings.map((b) => ({ name: b.name, level: b.level }))
    if (edit.victoryPoints) state.victoryPoints = edit.victoryPoints.filter((vp) => vp.points > 0)
    if (edit.resources) state.resources = edit.resources.filter((r) => r.amount > 0)
    if (edit.cores !== undefined) state.cores = edit.cores || []
    if (state.filePath) changed.add(state.filePath)
  }
  return {
    report: { savedFiles: [...changed], backups: [], warnings: [] },
    meta: structuredClone(demoMetaCache),
  }
}

async function demoMapPng(mode: MapMode | 'ids'): Promise<ArrayBuffer> {
  const canvas = document.createElement('canvas')
  canvas.width = demoWidth
  canvas.height = demoHeight
  const ctx = canvas.getContext('2d')
  if (!ctx) throw new Error('Canvas is unavailable')
  ctx.fillStyle = mode === 'ids' ? '#000000' : '#293a52'
  ctx.fillRect(0, 0, demoWidth, demoHeight)
  for (const region of demoRegions) {
    let color = region.color
    if (mode === 'ids') {
      const id = region.province
      color = `rgb(${id >> 16}, ${(id >> 8) & 255}, ${id & 255})`
    } else if (mode === 'political') {
      const owner = demoOwners[region.state]
      color = (owner && demoOwnerColors[owner]) || '#4e525c'
    } else if (mode === 'states') {
      color = demoStateColors[region.state]
    }
    ctx.fillStyle = color
    ctx.fillRect(region.x, region.y, 340, 120)
  }
  const blob = await new Promise<Blob | null>((resolve) =>
    canvas.toBlob(resolve, 'image/png'),
  )
  if (!blob) throw new Error('Could not encode the demo map')
  return blob.arrayBuffer()
}

function demoValidate(relative: string, content: string): Diagnostic[] {
  const lower = relative.toLowerCase()
  if (lower.endsWith('.yml') || lower.endsWith('.yaml')) {
    const diagnostics: Diagnostic[] = []
    content.split('\n').forEach((raw, index) => {
      const text = raw.trim()
      if (!text || text.startsWith('#')) return
      const withoutColon = text.endsWith(':') ? text.slice(0, -1) : text
      if (text.endsWith(':') && !withoutColon.includes(':') && !withoutColon.includes(' ')) {
        return
      }
      const colon = text.indexOf(':')
      const rest = colon === -1 ? '' : text.slice(colon + 1)
      if (colon === -1 || !rest.includes('"')) {
        diagnostics.push({
          severity: 'error',
          line: index + 1,
          column: 1,
          message: `expected 'KEY:version "value"', got '${text}'`,
        })
      }
    })
    return diagnostics
  }
  const opens = (content.match(/{/g) ?? []).length
  const closes = (content.match(/}/g) ?? []).length
  if (opens === closes) return []
  const line = content.split('\n').length
  return [
    {
      severity: 'error',
      line,
      column: 1,
      message: "unexpected end of input, expected '}'",
    },
  ]
}

const demoFiles: FileEntry[] = [
  { path: 'descriptor.mod', size: 180 },
  { path: 'common/national_focus/demo_focus.txt', size: 1560 },
  { path: 'events/demo_events.txt', size: 980 },
  { path: 'history/states/999-demo.txt', size: 520 },
  { path: 'localisation/english/demo_l_english.yml', size: 640 },
  { path: 'localisation/russian/demo_l_russian.yml', size: 640 },
]

const demoContents: Record<string, string> = {
  'descriptor.mod': `name = "Demo Mod"
version = "1.0"
supported_version = "1.15.*"
tags = { "Historical" "Gameplay" }
`,
  'common/national_focus/demo_focus.txt': `focus_tree = {
\tid = demo_focus_tree

\tcountry = {
\t\tfactor = 0
\t\tmodifier = {
\t\t\tadd = 10
\t\t\ttag = DEM
\t\t}
\t}

\tfocus = {
\t\tid = DEM_rebuild_the_nation
\t\ticon = GFX_focus_generic_industry
\t\tx = 0
\t\ty = 0
\t\tcost = 10
\t\tai_will_do = {
\t\t\tfactor = 1
\t\t}
\t\tcompletion_reward = {
\t\t\tadd_political_power = 25
\t\t}
\t}

\tfocus = {
\t\tid = DEM_expand_the_factory
\t\ticon = GFX_focus_generic_industry
\t\tx = 1
\t\ty = 0
\t\tcost = 10
\t\tprerequisite = { focus = DEM_rebuild_the_nation }
\t\tcompletion_reward = {
\t\t\t999 = {
\t\t\t\tadd_building_construction = {
\t\t\t\t\ttype = industrial_complex
\t\t\t\t\tlevel = 1
\t\t\t\t\tinstant_build = yes
\t\t\t\t}
\t\t\t}
\t\t}
\t}
}
`,
  'events/demo_events.txt': `add_namespace = demo

country_event = {
\tid = demo.1
\ttitle = demo.1.t
\tdesc = demo.1.d
\tpicture = GFX_report_event_generic_parliament

\tis_triggered_only = yes

\toption = {
\t\tname = demo.1.a
\t\tadd_political_power = 50
\t}
}
`,
  'history/states/999-demo.txt': `state = {
\tid = 999
\tname = "Demo State"
\tmanpower = 120000
\tstate_category = town

\thistory = {
\t\towner = DEM
\t\tbuildings = {
\t\t\tinfrastructure = 3
\t\t\tindustrial_complex = 2
\t\t}
\t}

\tprovinces = { 1 2 3 4 5 }
}
`,
  'localisation/english/demo_l_english.yml': `l_english:
 demo.1.t:0 "A New Beginning"
 demo.1.d:0 "Our nation stands at a crossroads."
 demo.1.a:0 "For the people!"
`,
  'localisation/russian/demo_l_russian.yml': `l_russian:
 demo.1.t:0 "Новое начало"
 demo.1.d:0 "Наша страна на перепутье."
 demo.1.a:0 "Ради народа!"
`,
}

const demoProject: ProjectInfo = {
  root: 'C:\\Documents\\Paradox Interactive\\Hearts of Iron IV\\mod\\demo_mod',
  name: 'Demo Mod',
  descriptor: {
    name: 'Demo Mod',
    supportedVersion: '1.15.*',
    version: '1.0',
    tags: ['Historical', 'Gameplay'],
    dependencies: [],
    path: 'mod/demo_mod',
  },
  baseGame: 'C:\\Program Files (x86)\\Steam\\steamapps\\common\\Hearts of Iron IV',
  inventory: {
    provincesBmp: true,
    definitionCsv: true,
    defaultMap: true,
    stateFiles: 42,
    focusFiles: ['common/national_focus/demo.txt'],
    eventFiles: ['events/demo.txt'],
    localisationFiles: 3,
    hasDescriptor: true,
  },
  warnings: [],
}

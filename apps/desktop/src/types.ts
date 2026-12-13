export type DescriptorInfo = {
  name?: string | null
  supportedVersion?: string | null
  version?: string | null
  tags: string[]
  dependencies: string[]
  path?: string | null
}

export type Inventory = {
  provincesBmp: boolean
  definitionCsv: boolean
  defaultMap: boolean
  stateFiles: number
  focusFiles: string[]
  eventFiles: string[]
  localisationFiles: number
  hasDescriptor: boolean
}

export type ProjectInfo = {
  root: string
  name: string
  descriptor?: DescriptorInfo | null
  baseGame?: string | null
  dependencyRoots?: string[]
  inventory: Inventory
  warnings: string[]
}

export type PluginInfo = {
  id: string
  name: string
  version: string
  apiVersion: number
  description: string
  enabled: boolean
  folder: string
}

export type PluginIssue = { folder: string; message: string }

export type PluginCatalog = {
  directory: string
  plugins: PluginInfo[]
  issues: PluginIssue[]
}

export type FileEntry = {
  path: string
  size: number
}

export type FileSource = 'mod' | 'base'

export type FileContent = {
  path: string
  source: FileSource
  content: string
  hadBom: boolean
  eol: 'crlf' | 'lf'
  readOnly: boolean
}

export type SaveOutcome = {
  backup?: string | null
}

export type Diagnostic = {
  severity: 'error' | 'warning'
  line: number
  column: number
  message: string
}

export type MapMode = 'political' | 'states' | 'terrain'

export type MapBuilding = {
  name: string
  level: number
}

export type MapVictoryPoint = {
  province: number
  points: number
}

export type MapResource = {
  name: string
  amount: number
}

export type MapVictoryPointEdit = {
  province: number
  points: number
}

export type MapResourceEdit = {
  name: string
  amount: number
}

export type MapBuildingEdit = {
  name: string
  level: number
  province?: number | null
}

export type MapState = {
  id: number
  name: string | null
  owner: string | null
  controller: string | null
  category: string | null
  manpower: number
  provinces: number
  buildings: MapBuilding[]
  victoryPoints: MapVictoryPoint[]
  resources: MapResource[]
  cores: string[]
  filePath: string | null
  fileSource: FileSource
  bbox: [number, number, number, number] | null
}

export type MapMeta = {
  width: number
  height: number
  mapSource: FileSource
  states: MapState[]
  categories: string[]
  provinceStates: number[]
}

export type StateEdit = {
  id: number
  owner?: string | null
  controller?: string | null
  manpower?: number | null
  category?: string | null
  buildings?: MapBuildingEdit[] | null
  victoryPoints?: MapVictoryPointEdit[] | null
  resources?: MapResourceEdit[] | null
  cores?: string[] | null
}

export type StateDraft = {
  owner: string
  controller: string
  manpower: string
  category: string
  buildings: MapBuildingEdit[]
  victoryPoints: MapVictoryPointEdit[]
  resources: MapResourceEdit[]
  cores: string[]
}

export type SaveStatesReport = {
  savedFiles: string[]
  backups: string[]
  warnings: string[]
}

export type SaveStatesResult = {
  report: SaveStatesReport
  meta: MapMeta
}

export type AssetEntry = {
  relPath: string
  name: string
  isDir: boolean
  size: number
}

export type FlagReport = {
  tag: string
  written: string[]
  backups: string[]
  warnings: string[]
}

export type FocusReward = {
  raw: RawEntry[]
}

export type RawEntry = {
  key?: string | null
  op?: string | null
  value: RawValue
}

export type RawValue = string | RawEntry[]

export type FocusModifier = {
  add?: number | null
  tag?: string | null
}

export type FocusCountry = {
  factor?: number | null
  modifier?: FocusModifier | null
}

export type Focus = {
  id: string
  icon?: string | null
  x: number
  y: number
  cost: number
  prerequisite: string[]
  mutuallyExclusive: string[]
  aiWillDo?: number | null
  completionReward?: FocusReward | null
}

export type FocusTree = {
  country?: FocusCountry | null
  focuses: Focus[]
  filePath: string
}

export type FocusLoc = {
  title?: string | null
  desc?: string | null
}

export type FocusEditAction = 'update' | 'delete' | 'add'

export type RewardLine = {
  key: string
  op?: string | null
  value: string
}

export type FocusEdit = {
  id: string
  action: FocusEditAction
  x?: number | null
  y?: number | null
  cost?: number | null
  icon?: string | null
  prerequisite?: string[] | null
  mutuallyExclusive?: string[] | null
  completionReward?: RewardLine[] | null
}

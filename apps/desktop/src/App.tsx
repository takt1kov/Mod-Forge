import { useEffect, useState } from 'react'
import { useTranslation } from 'react-i18next'
import i18n from './i18n'
import { detectBaseGame, isTauri, pickDirectory, scanProject } from './api'
import {
  loadRecent,
  loadSettings,
  pushRecent,
  saveSettings,
  type Recent,
  type Settings,
} from './storage'
import type { ProjectInfo } from './types'
import Sidebar, { type ModuleId } from './components/Sidebar'
import ProjectPanel from './components/ProjectPanel'
import SettingsPanel from './components/SettingsPanel'
import FilesPanel from './components/FilesPanel'
import AssetsPanel from './components/AssetsPanel'
import PluginsPanel from './components/PluginsPanel'
import MapWorkspace from './components/map/MapWorkspace'
import FocusWorkspace from './components/focus/FocusWorkspace'
import ComingSoon from './components/ComingSoon'

const EMPTY_DEPENDENCY_ROOTS: string[] = []

export default function App() {
  const { t } = useTranslation()
  const [settings, setSettings] = useState<Settings>(() => loadSettings())
  const [recents, setRecents] = useState<Recent[]>(() => loadRecent())
  const [project, setProject] = useState<ProjectInfo | null>(null)
  const [active, setActive] = useState<ModuleId>('project')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [filesRequest, setFilesRequest] = useState<{ path: string; id: number } | null>(null)

  useEffect(() => {
    void i18n.changeLanguage(settings.language)
  }, [settings.language])

  function updateSettings(patch: Partial<Settings>) {
    setSettings((prev) => {
      const next = { ...prev, ...patch }
      saveSettings(next)
      return next
    })
  }

  async function openProject() {
    setError(null)
    const dir = isTauri ? await pickDirectory(t('project.pickTitle')) : ''
    if (dir === null) return

    setBusy(true)
    try {
      const info = await scanProjectWithDependencies(dir)
      setProject(info)
      setRecents(pushRecent(info))
      setActive('project')
    } catch (cause) {
      setError(String(cause))
    } finally {
      setBusy(false)
    }
  }

  async function openRecent(root: string) {
    setError(null)
    setBusy(true)
    try {
      const recent = loadRecent().find((item) => item.root === root)
      const info = await scanProjectWithDependencies(root, recent?.dependencyRoots ?? [])
      setProject(info)
      setRecents(pushRecent(info))
      setActive('project')
    } catch (cause) {
      setError(String(cause))
    } finally {
      setBusy(false)
    }
  }

  async function scanProjectWithDependencies(root: string, savedRoots: string[] = []): Promise<ProjectInfo> {
    const projectInfo = await scanProject(root, settings.baseGamePath || null)
    const dependencies = projectInfo.descriptor?.dependencies ?? []
    const dependencyRoots: string[] = []
    const normalize = (value: string) => value.trim().replace(/^"|"$/g, '').toLocaleLowerCase()

    for (let index = 0; index < dependencies.length; index += 1) {
      const dependencyName = dependencies[index]
      let dependencyRoot: string | null = savedRoots[index] ?? null
      let dependencyInfo: ProjectInfo | null = null

      if (dependencyRoot) {
        try { dependencyInfo = await scanProject(dependencyRoot, settings.baseGamePath || null) }
        catch { dependencyInfo = null; dependencyRoot = null }
        if (dependencyInfo?.descriptor?.name && normalize(dependencyInfo.descriptor.name) !== normalize(dependencyName)) {
          dependencyInfo = null
          dependencyRoot = null
        }
      }

      while (!dependencyRoot) {
        const selected = await pickDirectory(t('project.pickDependency', { name: dependencyName }))
        if (!selected) throw new Error(t('project.dependencyRequired', { name: dependencyName }))
        dependencyInfo = await scanProject(selected, settings.baseGamePath || null)
        if (!dependencyInfo.descriptor?.name) {
          throw new Error(t('project.dependencyDescriptorMissing', { path: selected }))
        }
        if (normalize(dependencyInfo.descriptor.name) !== normalize(dependencyName)) {
          throw new Error(t('project.dependencyMismatch', { expected: dependencyName, actual: dependencyInfo.descriptor.name }))
        }
        dependencyRoot = dependencyInfo.root
      }
      dependencyRoots.push(dependencyRoot)
    }

    return { ...projectInfo, dependencyRoots }
  }

  async function autodetectBaseGame() {
    setBusy(true)
    try {
      const path = await detectBaseGame()
      updateSettings({ baseGamePath: path ?? '' })
    } finally {
      setBusy(false)
    }
  }

  let content
  switch (active) {
    case 'project':
      content = (
        <ProjectPanel
          project={project}
          recents={recents}
          busy={busy}
          error={error}
          onOpen={openProject}
          onOpenRecent={openRecent}
          onGo={setActive}
        />
      )
      break
    case 'files':
      content = (
        <FilesPanel
          project={project}
          baseGamePath={settings.baseGamePath}
          openRequest={filesRequest}
          onGoProject={() => setActive('project')}
        />
      )
      break
    case 'assets':
      content = <AssetsPanel project={project} />
      break
    case 'plugins':
      content = <PluginsPanel />
      break
    case 'settings':
      content = (
        <SettingsPanel
          settings={settings}
          onChange={updateSettings}
          onDetect={autodetectBaseGame}
          busy={busy}
        />
      )
      break
    default:
      content = <ComingSoon module={active} />
  }

  if (active === 'map' && project) {
    return (
      <MapWorkspace
        project={project}
        settings={settings}
        onSettingsChange={updateSettings}
        onExit={() => setActive('project')}
      />
    )
  }

  if (active === 'focus' && project) {
    return (
      <FocusWorkspace
        root={project.root}
        baseGame={project.baseGame || settings.baseGamePath || null}
        dependencyRoots={project.dependencyRoots ?? EMPTY_DEPENDENCY_ROOTS}
        onExit={() => setActive('project')}
        onOpenFile={(path) => {
          setFilesRequest({ path, id: Date.now() })
          setActive('files')
        }}
      />
    )
  }

  return (
    <div
      className="app"
      onContextMenu={(e) => e.preventDefault()}
    >
      <header className="topbar">
        <div className="brand">
          <div className="brand-mark">MF</div>
          <div className="brand-text">
            <div className="brand-name">{t('app.name')}</div>
            <div className="brand-sub">{t('app.subtitle')}</div>
          </div>
        </div>
        <div className="topbar-right">
          {project && (
            <span className="project-chip" title={project.root}>
              {project.name}
            </span>
          )}
          <div className="lang-switch" role="group" aria-label="Language">
            <button
              className={settings.language === 'ru' ? 'active' : ''}
              onClick={() => updateSettings({ language: 'ru' })}
            >
              RU
            </button>
            <button
              className={settings.language === 'en' ? 'active' : ''}
              onClick={() => updateSettings({ language: 'en' })}
            >
              EN
            </button>
          </div>
        </div>
      </header>

      <div className="body">
        <Sidebar active={active} onSelect={setActive} />
        <main className="content">{content}</main>
      </div>

      <footer className="statusbar">
        <span className={`status-dot ${isTauri ? 'ok' : 'warn'}`} />
        <span>{isTauri ? t('status.desktop') : t('status.browser')}</span>
        <span className="spacer" />
        <span className={project?.baseGame ? 'ok-text' : 'warn-text'}>
          {project?.baseGame ? t('status.baseGameOk') : t('status.baseGameNone')}
        </span>
        <span className="muted">v0.1.0</span>
      </footer>
    </div>
  )
}

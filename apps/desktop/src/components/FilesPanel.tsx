import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import CodeMirror from '@uiw/react-codemirror'
import { keymap } from '@codemirror/view'
import {
  listProjectFiles,
  readProjectFile,
  saveProjectFile,
  validateFile,
} from '../api'
import { pdxExtensions } from '../editor/pdx'
import type {
  Diagnostic,
  FileContent,
  FileEntry,
  ProjectInfo,
} from '../types'

type Props = {
  project: ProjectInfo | null
  baseGamePath: string
  openRequest?: { path: string; id: number } | null
  onGoProject: () => void
}

export default function FilesPanel({ project, baseGamePath, openRequest, onGoProject }: Props) {
  const { t } = useTranslation()
  const [files, setFiles] = useState<FileEntry[]>([])
  const [loading, setLoading] = useState(false)
  const [listError, setListError] = useState<string | null>(null)
  const [filter, setFilter] = useState('')
  const [file, setFile] = useState<FileContent | null>(null)
  const [original, setOriginal] = useState('')
  const [content, setContent] = useState('')
  const [diagnostics, setDiagnostics] = useState<Diagnostic[]>([])
  const [saving, setSaving] = useState(false)
  const [notice, setNotice] = useState<string | null>(null)
  const [error, setError] = useState<string | null>(null)
  const validateSeq = useRef(0)
  const saveRef = useRef<() => void>(() => {})
  const draftsRef = useRef<Record<string, string>>({})

  const dirty = file !== null && content !== original

  const loadFiles = useCallback(async () => {
    if (!project) return
    setLoading(true)
    setListError(null)
    try {
      setFiles(await listProjectFiles(project.root))
    } catch (cause) {
      setListError(String(cause))
    } finally {
      setLoading(false)
    }
  }, [project])

  useEffect(() => {
    setFile(null)
    setOriginal('')
    setContent('')
    setDiagnostics([])
    setError(null)
    setNotice(null)
    setFilter('')
    setFiles([])
    draftsRef.current = {}
    if (project) void loadFiles()
  }, [project, loadFiles])

  useEffect(() => {
    if (openRequest && project) void openFile(openRequest.path)
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [openRequest, project])

  useEffect(() => {
    if (!notice) return
    const timer = setTimeout(() => setNotice(null), 8000)
    return () => clearTimeout(timer)
  }, [notice])

  useEffect(() => {
    if (!file) return
    const seq = ++validateSeq.current
    const timer = setTimeout(() => {
      void validateFile(file.path, content)
        .then((result) => {
          if (validateSeq.current === seq) setDiagnostics(result)
        })
        .catch(() => {
          /* validation is best effort */
        })
    }, 450)
    return () => clearTimeout(timer)
  }, [file, content])

  async function openFile(path: string) {
    if (!project) return
    if (file && content !== original) {
      draftsRef.current[file.path] = content
    }
    setError(null)
    setNotice(null)
    try {
      const read = await readProjectFile(project.root, baseGamePath || null, path, project.dependencyRoots ?? [])
      const draft = draftsRef.current[read.path]
      setFile(read)
      setOriginal(read.content)
      setContent(draft ?? read.content)
      setDiagnostics([])
    } catch (cause) {
      setError(t('files.loadError', { msg: String(cause) }))
    }
  }

  async function save() {
    if (!project || !file || file.readOnly || !dirty) return
    setSaving(true)
    setError(null)
    try {
      const outcome = await saveProjectFile(
        project.root,
        file.path,
        content,
        file.hadBom,
        file.eol,
      )
      delete draftsRef.current[file.path]
      setOriginal(content)
      setNotice(
        outcome.backup
          ? t('files.backup', { path: outcome.backup })
          : t('files.saved'),
      )
    } catch (cause) {
      setError(t('files.saveError', { msg: String(cause) }))
    } finally {
      setSaving(false)
    }
  }

  function revert() {
    if (!file) return
    delete draftsRef.current[file.path]
    setContent(original)
    setDiagnostics([])
  }

  useEffect(() => {
    saveRef.current = () => {
      void save()
    }
  })

  const extensions = useMemo(
    () => [
      ...pdxExtensions,
      keymap.of([
        {
          key: 'Mod-s',
          run: () => {
            saveRef.current()
            return true
          },
        },
      ]),
    ],
    [],
  )

  const visible = files.filter((entry) =>
    entry.path.toLowerCase().includes(filter.toLowerCase()),
  )
  const groups = new Map<string, FileEntry[]>()
  for (const entry of visible) {
    const slash = entry.path.lastIndexOf('/')
    const dir = slash === -1 ? '' : entry.path.slice(0, slash)
    const bucket = groups.get(dir)
    if (bucket) bucket.push(entry)
    else groups.set(dir, [entry])
  }
  const sortedGroups = [...groups.entries()].sort((a, b) =>
    a[0].localeCompare(b[0]),
  )

  if (!project) {
    return (
      <div className="panel">
        <div className="panel-head">
          <div>
            <h1>{t('files.title')}</h1>
            <p className="muted">{t('files.noProject')}</p>
          </div>
        </div>
        <button className="btn primary" onClick={onGoProject}>
          {t('files.goProject')}
        </button>
      </div>
    )
  }

  return (
    <div className="files-layout">
      <aside className="file-pane">
        <div className="file-toolbar">
          <input
            className="input"
            placeholder={t('files.search')}
            value={filter}
            onChange={(event) => setFilter(event.target.value)}
          />
          <button
            className="btn icon"
            onClick={() => void loadFiles()}
            disabled={loading}
            title={t('files.refresh')}
          >
            ⟳
          </button>
        </div>
        {listError && <div className="notice error">{listError}</div>}
        <div className="file-scroll">
          {loading && <div className="file-hint">{t('common.searching')}</div>}
          {!loading && visible.length === 0 && (
            <div className="file-hint">{t('files.empty')}</div>
          )}
          {!loading &&
            sortedGroups.map(([dir, entries]) => (
              <div key={dir || '/'} className="file-group">
                <div className="file-group-title" title={dir || undefined}>
                  {dir || t('files.root')}
                </div>
                {entries.map((entry) => {
                  const name = entry.path.split('/').pop() ?? entry.path
                  return (
                    <button
                      key={entry.path}
                      className={`file-item ${file?.path === entry.path ? 'active' : ''}`}
                      onClick={() => void openFile(entry.path)}
                      title={entry.path}
                    >
                      {name}
                    </button>
                  )
                })}
              </div>
            ))}
        </div>
      </aside>

      <section className="editor-pane">
        {file ? (
          <>
            <div className="editor-toolbar">
              <div className="editor-path">
                <span className="mono" title={file.path}>
                  {file.path}
                </span>
                <span className={`source-badge ${file.source}`}>
                  {t(file.source === 'base' ? 'files.base' : 'files.mod')}
                </span>
                {dirty && (
                  <span className="dirty-dot" title={t('files.dirty')} />
                )}
              </div>
              <button
                className="btn small"
                onClick={revert}
                disabled={!dirty}
              >
                {t('files.revert')}
              </button>
              <button
                className="btn primary small"
                onClick={() => void save()}
                disabled={!dirty || file.readOnly || saving}
              >
                {saving ? t('files.saving') : t('files.save')}
              </button>
            </div>
            {file.readOnly && <div className="notice">{t('files.readonly')}</div>}
            {error && <div className="notice error">{error}</div>}
            {notice && <div className="notice ok">{notice}</div>}
            <div className="editor-host">
              <CodeMirror
                value={content}
                height="100%"
                theme="none"
                extensions={extensions}
                editable={!file.readOnly}
                basicSetup={{ autocompletion: false }}
                onChange={(value) => setContent(value)}
              />
            </div>
            <div className="diagnostics">
              <div className="diagnostics-head">
                {diagnostics.length === 0 ? (
                  <span className="muted">{t('files.noIssues')}</span>
                ) : (
                  <span
                    className={
                      diagnostics.some((item) => item.severity === 'error')
                        ? 'err-text'
                        : 'warn-text'
                    }
                  >
                    {t('files.issues', { n: diagnostics.length })}
                  </span>
                )}
              </div>
              {diagnostics.length > 0 && (
                <ul>
                  {diagnostics.map((item, index) => (
                    <li
                      key={`${item.line}-${item.column}-${index}`}
                      className={item.severity}
                    >
                      <span className="diag-pos mono">
                        {item.line}:{item.column}
                      </span>
                      <span>{item.message}</span>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          </>
        ) : (
          <>
            {error && <div className="notice error">{error}</div>}
            <div className="placeholder-box">{t('files.select')}</div>
          </>
        )}
      </section>
    </div>
  )
}

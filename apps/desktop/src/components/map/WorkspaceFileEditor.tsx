import { useEffect, useMemo, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'
import CodeMirror from '@uiw/react-codemirror'
import { keymap } from '@codemirror/view'
import { readProjectFile, saveProjectFile, validateFile } from '../../api'
import { pdxExtensions } from '../../editor/pdx'
import type { Diagnostic, FileContent } from '../../types'

type Props = { root: string; baseGame: string | null; dependencyRoots?: string[]; path: string; onDirtyChange: (dirty: boolean) => void }
const EMPTY_DEPENDENCY_ROOTS: string[] = []

export default function WorkspaceFileEditor({ root, baseGame, dependencyRoots = EMPTY_DEPENDENCY_ROOTS, path, onDirtyChange }: Props) {
  const { t } = useTranslation()
  const draftKey = `modforge-file-draft:${encodeURIComponent(root.toLowerCase())}:${path}`
  const [file, setFile] = useState<FileContent | null>(null)
  const [original, setOriginal] = useState('')
  const [content, setContent] = useState('')
  const [diagnostics, setDiagnostics] = useState<Diagnostic[]>([])
  const [error, setError] = useState<string | null>(null)
  const [saving, setSaving] = useState(false)
  const saveRef = useRef<() => void>(() => {})
  const dirtyCallback = useRef(onDirtyChange)
  dirtyCallback.current = onDirtyChange
  const dirty = !!file && content !== original

  useEffect(() => { dirtyCallback.current(dirty) }, [dirty, path])
  useEffect(() => {
    let cancelled = false
    setFile(null); setError(null)
    void readProjectFile(root, baseGame, path, dependencyRoots).then((data) => {
      if (cancelled) return
      if (data.readOnly) throw new Error(t('files.readonly'))
      const stored = localStorage.getItem(draftKey)
      setFile(data); setOriginal(data.content); setContent(stored ?? data.content)
    }).catch((cause) => { if (!cancelled) setError(t('files.loadError', { msg: String(cause) })) })
    return () => { cancelled = true }
  }, [root, baseGame, dependencyRoots, path, draftKey, t])

  useEffect(() => {
    if (!file) return
    const timer = setTimeout(() => { void validateFile(path, content).then(setDiagnostics).catch(() => {}) }, 450)
    return () => clearTimeout(timer)
  }, [file, path, content])

  function edit(value: string) {
    setContent(value)
    if (value === original) localStorage.removeItem(draftKey)
    else localStorage.setItem(draftKey, value)
  }

  async function save() {
    if (!file || !dirty || saving) return
    setSaving(true); setError(null)
    try {
      const issues = await validateFile(path, content)
      setDiagnostics(issues)
      const errors = issues.filter((issue) => issue.severity === 'error')
      if (errors.length) throw new Error(t('files.issues', { n: errors.length }))
      await saveProjectFile(root, path, content, file.hadBom, file.eol)
      setOriginal(content); localStorage.removeItem(draftKey)
    } catch (cause) { setError(t('files.saveError', { msg: String(cause) })) }
    finally { setSaving(false) }
  }
  saveRef.current = () => { void save() }
  const extensions = useMemo(() => [...pdxExtensions, keymap.of([{ key: 'Mod-s', run: () => { saveRef.current(); return true } }])], [])

  return <section className="workspace-file-editor">
    <header className="workspace-file-header">
      <div><strong>{path.split(/[\\/]/).pop()}</strong><small>{path}{dirty ? ` · ${t('files.dirty')}` : ''}</small></div>
      <div className="workspace-file-actions">
        {dirty && <button className="btn" onClick={() => { edit(original); setDiagnostics([]) }}>{t('files.revert')}</button>}
        <button className="btn btn-primary" disabled={!dirty || saving} onClick={() => void save()}>{saving ? t('files.saving') : t('files.save')}</button>
      </div>
    </header>
    {error && <div className="workspace-file-message error">{error}</div>}
    {file && <CodeMirror value={content} onChange={edit} extensions={extensions} height="100%" theme="none" className="workspace-file-codemirror" />}
    {file && diagnostics.length > 0 && <footer className="workspace-file-diagnostics">{t('files.issues', { n: diagnostics.length })}</footer>}
  </section>
}

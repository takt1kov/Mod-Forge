import { useCallback, useEffect, useMemo, useState } from 'react'
import { useTranslation } from 'react-i18next'
import {
  assetThumb,
  assetsRoot,
  convertFlag,
  createAssetDir,
  deleteAsset,
  isImageName,
  listAssets,
  renameAsset,
} from '../api'
import type { AssetEntry, ProjectInfo } from '../types'

type Props = {
  project: ProjectInfo | null
}

type DialogKind = 'new-dir' | 'rename' | 'delete' | 'flag' | null

type Notice = { kind: 'ok' | 'warn' | 'error'; text: string }

function parentOf(relative: string) {
  const index = relative.lastIndexOf('/')
  return index === -1 ? '' : relative.slice(0, index)
}

function baseName(relative: string) {
  const index = relative.lastIndexOf('/')
  return index === -1 ? relative : relative.slice(index + 1)
}

function depthOf(relative: string) {
  return relative.split('/').length - 1
}

function formatSize(bytes: number) {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
}

function hasInvalidTag(tag: string) {
  return !/^[A-Z0-9]{2,5}$/.test(tag.trim().toUpperCase())
}

export default function AssetsPanel({ project }: Props) {
  const { t } = useTranslation()
  const [rootPath, setRootPath] = useState<string | null>(null)
  const [entries, setEntries] = useState<AssetEntry[]>([])
  const [loading, setLoading] = useState(true)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [currentDir, setCurrentDir] = useState('')
  const [selected, setSelected] = useState<string | null>(null)
  const [thumbUrl, setThumbUrl] = useState<string | null>(null)
  const [previewError, setPreviewError] = useState<string | null>(null)
  const [notice, setNotice] = useState<Notice | null>(null)
  const [dialog, setDialog] = useState<DialogKind>(null)
  const [input, setInput] = useState('')
  const [flagTag, setFlagTag] = useState('')
  const [dialogError, setDialogError] = useState<string | null>(null)

  const load = useCallback(async () => {
    setLoading(true)
    setError(null)
    try {
      const [root, tree] = await Promise.all([assetsRoot(), listAssets()])
      setRootPath(root)
      setEntries(tree)
      setCurrentDir((dir) =>
        dir === '' || tree.some((entry) => entry.isDir && entry.relPath === dir) ? dir : '',
      )
    } catch (cause) {
      setError(String(cause))
    } finally {
      setLoading(false)
    }
  }, [])

  useEffect(() => {
    void load()
  }, [load])

  useEffect(() => {
    let disposed = false
    let url: string | null = null
    setThumbUrl(null)
    setPreviewError(null)
    if (!selected) return undefined
    if (!isImageName(selected)) {
      setPreviewError(t('assets.notImage'))
      return undefined
    }
    assetThumb(selected)
      .then((buffer) => {
        if (disposed) return
        url = URL.createObjectURL(new Blob([buffer], { type: 'image/png' }))
        setThumbUrl(url)
      })
      .catch((cause) => {
        if (!disposed) setPreviewError(String(cause))
      })
    return () => {
      disposed = true
      if (url) URL.revokeObjectURL(url)
    }
  }, [selected, t])

  useEffect(() => {
    if (!notice) return undefined
    const timer = window.setTimeout(() => setNotice(null), 7000)
    return () => window.clearTimeout(timer)
  }, [notice])

  const dirs = useMemo(
    () =>
      entries
        .filter((entry) => entry.isDir)
        .sort((a, b) => a.relPath.localeCompare(b.relPath)),
    [entries],
  )

  const current = useMemo(() => {
    const children = entries.filter((entry) => parentOf(entry.relPath) === currentDir)
    return {
      dirs: children
        .filter((entry) => entry.isDir)
        .sort((a, b) => a.name.localeCompare(b.name)),
      files: children
        .filter((entry) => !entry.isDir)
        .sort((a, b) => a.name.localeCompare(b.name)),
    }
  }, [entries, currentDir])

  const selectedEntry = selected
    ? entries.find((entry) => entry.relPath === selected) ?? null
    : null

  function openDir(relative: string) {
    setCurrentDir(relative)
    setSelected(null)
  }

  function openDialog(kind: DialogKind) {
    setDialogError(null)
    setDialog(kind)
    if (kind === 'new-dir') setInput('')
    if (kind === 'rename' && selected) setInput(baseName(selected))
    if (kind === 'flag') setFlagTag('')
  }

  async function submitDialog() {
    if (!dialog || busy) return
    setBusy(true)
    setDialogError(null)
    try {
      if (dialog === 'new-dir') {
        const name = input.trim()
        if (!name) throw new Error(t('assets.nameRequired'))
        await createAssetDir(currentDir, name)
        setNotice({ kind: 'ok', text: t('assets.folderCreated') })
      } else if (dialog === 'rename' && selected) {
        const name = input.trim()
        if (!name) throw new Error(t('assets.nameRequired'))
        const rel = await renameAsset(selected, name)
        setSelected(rel)
        setNotice({ kind: 'ok', text: t('assets.renamed') })
      } else if (dialog === 'delete' && selected) {
        await deleteAsset(selected)
        setSelected(null)
        setNotice({ kind: 'ok', text: t('assets.deleted') })
      } else if (dialog === 'flag') {
        if (!project) throw new Error(t('assets.needProject'))
        if (!selected) throw new Error(t('assets.hint'))
        if (hasInvalidTag(flagTag)) throw new Error(t('assets.flagTagError'))
        const report = await convertFlag(project.root, selected, flagTag)
        const backupNote =
          report.backups.length > 0
            ? ` ${t('assets.flagBackups', { n: report.backups.length })}`
            : ''
        setNotice({
          kind: 'ok',
          text: `${t('assets.flagDone', { n: report.written.length })}${backupNote}`,
        })
      }
      setDialog(null)
      await load()
    } catch (cause) {
      setDialogError(String(cause))
    } finally {
      setBusy(false)
    }
  }

  return (
    <section className="panel assets-panel">
      <header className="panel-head">
        <div>
          <h1>{t('assets.title')}</h1>
          <p className="muted small mono">{rootPath ?? t('map.loadingShort')}</p>
        </div>
        <div className="assets-actions">
          <button className="btn" onClick={() => void load()} disabled={loading || busy}>
            {t('assets.refresh')}
          </button>
          <button className="btn primary" onClick={() => openDialog('new-dir')} disabled={loading || busy}>
            {t('assets.newFolder')}
          </button>
        </div>
      </header>

      {error && <div className="notice error">{error}</div>}
      {notice && <div className={`notice ${notice.kind}`}>{notice.text}</div>}

      <div className="assets-layout">
        <aside className="assets-tree">
          <button
            className={`asset-tree-item ${currentDir === '' ? 'active' : ''}`}
            onClick={() => openDir('')}
          >
            {t('assets.root')}
          </button>
          {dirs.map((dir) => (
            <button
              key={dir.relPath}
              className={`asset-tree-item ${currentDir === dir.relPath ? 'active' : ''}`}
              style={{ paddingLeft: 14 + depthOf(dir.relPath) * 14 }}
              onClick={() => openDir(dir.relPath)}
              title={dir.relPath}
            >
              <span className="asset-folder-icon" aria-hidden />
              {dir.name}
            </button>
          ))}
        </aside>

        <div className="assets-main">
          <div className="assets-path mono">
            /{currentDir ? ` ${currentDir.split('/').join(' / ')}` : ''}
          </div>
          {current.dirs.length === 0 && current.files.length === 0 ? (
            <div className="assets-empty muted">
              {t('assets.empty')}
              <span className="mono">{rootPath ?? ''}</span>
            </div>
          ) : (
            <ul className="asset-list">
              {current.dirs.map((dir) => (
                <li key={dir.relPath}>
                  <button
                    className={`asset-row folder ${selected === dir.relPath ? 'active' : ''}`}
                    onClick={() => setSelected(dir.relPath)}
                    onDoubleClick={() => openDir(dir.relPath)}
                  >
                    <span className="asset-folder-icon" aria-hidden />
                    <span className="asset-name">{dir.name}</span>
                    <span className="asset-size muted">{t('assets.folder')}</span>
                  </button>
                </li>
              ))}
              {current.files.map((file) => (
                <li key={file.relPath}>
                  <button
                    className={`asset-row ${selected === file.relPath ? 'active' : ''}`}
                    onClick={() => setSelected(file.relPath)}
                  >
                    <span
                      className={`asset-file-icon ${isImageName(file.name) ? 'image' : ''}`}
                      aria-hidden
                    />
                    <span className="asset-name">{file.name}</span>
                    <span className="asset-size muted mono">{formatSize(file.size)}</span>
                  </button>
                </li>
              ))}
            </ul>
          )}
        </div>

        <aside className="assets-preview">
          {!selectedEntry ? (
            <p className="muted small">{t('assets.hint')}</p>
          ) : (
            <>
              <div className="asset-thumb">
                {thumbUrl ? (
                  <img src={thumbUrl} alt={selectedEntry.name} />
                ) : (
                  <span className="muted small">
                    {previewError ?? t('assets.thumbLoading')}
                  </span>
                )}
              </div>
              <dl className="meta">
                <div>
                  <dt>{t('assets.name')}</dt>
                  <dd className="mono">{selectedEntry.name}</dd>
                </div>
                <div>
                  <dt>{t('assets.size')}</dt>
                  <dd className="mono">{formatSize(selectedEntry.size)}</dd>
                </div>
                <div>
                  <dt>{t('assets.path')}</dt>
                  <dd className="mono small">{selectedEntry.relPath}</dd>
                </div>
              </dl>
              <div className="asset-actions">
                <button
                  className="btn primary"
                  onClick={() => openDialog('flag')}
                  disabled={!project || !isImageName(selectedEntry.name) || busy}
                  title={project ? '' : t('assets.needProject')}
                >
                  {t('assets.makeFlag')}
                </button>
                <button className="btn" onClick={() => openDialog('rename')} disabled={busy}>
                  {t('assets.rename')}
                </button>
                <button className="btn" onClick={() => openDialog('delete')} disabled={busy}>
                  {t('assets.delete')}
                </button>
              </div>
            </>
          )}
        </aside>
      </div>

      {dialog && (
        <div className="modal-backdrop" onClick={() => !busy && setDialog(null)}>
          <div className="modal-card" onClick={(event) => event.stopPropagation()}>
            <header className="modal-head">
              <h2>
                {dialog === 'new-dir' && t('assets.newFolder')}
                {dialog === 'rename' && t('assets.rename')}
                {dialog === 'delete' && t('assets.deleteTitle')}
                {dialog === 'flag' && t('assets.flagTitle')}
              </h2>
              <button className="icon-btn" onClick={() => !busy && setDialog(null)} disabled={busy}>
                ×
              </button>
            </header>

            {(dialog === 'new-dir' || dialog === 'rename') && (
              <>
                <label className="state-field">
                  <span>{dialog === 'new-dir' ? t('assets.folderName') : t('assets.namePrompt')}</span>
                  <input
                    autoFocus
                    value={input}
                    onChange={(event) => setInput(event.target.value)}
                    onKeyDown={(event) => {
                      if (event.key === 'Enter') void submitDialog()
                    }}
                  />
                </label>
                <div className="modal-actions">
                  <button className="btn small" onClick={() => setDialog(null)} disabled={busy}>
                    {t('assets.cancel')}
                  </button>
                  <button className="btn primary small" onClick={() => void submitDialog()} disabled={busy}>
                    {dialog === 'new-dir' ? t('assets.create') : t('assets.rename')}
                  </button>
                </div>
              </>
            )}

            {dialog === 'delete' && (
              <>
                <p className="muted">
                  {t('assets.deleteText', { name: selected ? baseName(selected) : '' })}
                </p>
                <div className="modal-actions">
                  <button className="btn small" onClick={() => setDialog(null)} disabled={busy}>
                    {t('assets.cancel')}
                  </button>
                  <button className="btn primary small" onClick={() => void submitDialog()} disabled={busy}>
                    {t('assets.delete')}
                  </button>
                </div>
              </>
            )}

            {dialog === 'flag' && (
              <>
                <label className="state-field">
                  <span>{t('assets.flagTag')}</span>
                  <input
                    autoFocus
                    value={flagTag}
                    maxLength={5}
                    placeholder="GER"
                    onChange={(event) => setFlagTag(event.target.value.toUpperCase())}
                    onKeyDown={(event) => {
                      if (event.key === 'Enter') void submitDialog()
                    }}
                  />
                </label>
                {thumbUrl && (
                  <div className="flag-preview">
                    <figure>
                      <img src={thumbUrl} alt="82x52" style={{ width: 82, height: 52 }} />
                      <figcaption>82×52</figcaption>
                    </figure>
                    <figure>
                      <img src={thumbUrl} alt="41x26" style={{ width: 41, height: 26 }} />
                      <figcaption>41×26</figcaption>
                    </figure>
                    <figure>
                      <img src={thumbUrl} alt="10x7" style={{ width: 10, height: 7 }} />
                      <figcaption>10×7</figcaption>
                    </figure>
                  </div>
                )}
                <p className="muted small">{t('assets.flagNote')}</p>
                {dialogError && <div className="notice error">{dialogError}</div>}
                <div className="modal-actions">
                  <button className="btn small" onClick={() => setDialog(null)} disabled={busy}>
                    {t('assets.cancel')}
                  </button>
                  <button
                    className="btn primary small"
                    onClick={() => void submitDialog()}
                    disabled={busy || hasInvalidTag(flagTag)}
                  >
                    {busy ? t('assets.converting') : t('assets.convert')}
                  </button>
                </div>
              </>
            )}

            {dialogError && dialog !== 'flag' && (
              <div className="notice error">{dialogError}</div>
            )}
          </div>
        </div>
      )}
    </section>
  )
}

import { invoke, isTauri } from '@tauri-apps/api/core'
import { FileCode2 } from 'lucide-react'
import { useEffect, useState } from 'react'
import type { LocalProfile } from './desktop'
import './discover.css'

type StudioDocument = { path: string; source: string; revision: string; backup: string | null }

export function StudioPanel({ profile }: { profile?: LocalProfile | null }) {
  const [files, setFiles] = useState<string[]>([])
  const [path, setPath] = useState('')
  const [document, setDocument] = useState<StudioDocument | null>(null)
  const [source, setSource] = useState('')
  const [intent, setIntent] = useState<'apply' | 'restore' | null>(null)
  const [working, setWorking] = useState(false)
  const [notice, setNotice] = useState('')
  const [error, setError] = useState('')
  const [refresh, setRefresh] = useState(0)
  const profileId = profile?.id
  const native = isTauri()

  useEffect(() => {
    let active = true
    setFiles([])
    setPath('')
    setDocument(null)
    setSource('')
    setIntent(null)
    setError('')
    if (native && profileId) {
      void invoke<string[]>('studio_list', { profileId }).then((result) => {
        if (active) setFiles(result)
      }).catch((failure) => {
        if (active) setError(String(failure))
      })
    }
    return () => { active = false }
  }, [native, profileId, refresh])

  useEffect(() => {
    if (!native || !profileId || !path) return
    let active = true
    setWorking(true)
    void invoke<StudioDocument>('studio_read', { profileId, path }).then((result) => {
      if (active) {
        setDocument(result)
        setSource(result.source)
      }
    }).catch((failure) => {
      if (active) setError(String(failure))
    }).finally(() => { if (active) setWorking(false) })
    return () => { active = false }
  }, [native, path, profileId])

  const fileChanged = !!document && source !== document.source
  const choose = (next: string) => {
    setPath(next)
    setDocument(null)
    setSource('')
    setIntent(null)
    setError('')
    setNotice('')
  }
  const apply = async () => {
    if (!document || !profileId || !intent) return
    setWorking(true)
    setError('')
    setNotice('')
    try {
      const base = { profileId, path: document.path, expected: document.revision }
      const result = await (intent === 'apply'
        ? invoke<StudioDocument>('studio_apply', { ...base, source })
        : invoke<StudioDocument>('studio_restore', base))
      setDocument(result)
      setSource(result.source)
      setIntent(null)
      setNotice(intent === 'apply' ? 'Проверка пройдена. Изменения сохранены.' : 'Предыдущий снимок восстановлен.')
    } catch (failure) { setError(String(failure))
    } finally { setWorking(false) }
  }

  if (!native) return null
  return <section className="studio-panel" aria-labelledby="studio-panel-title">
    <h2 id="studio-panel-title">eekrStudio</h2>
    {!profile ? <p className="shell-note">Выберите игровой профиль.</p> : <>
      <div className="shell-filters">
        <label><span>Файл конфигурации</span><select value={path} disabled={working || fileChanged}
          onChange={(event) => choose(event.target.value)}>
          <option value="">Выбрать файл</option>
          {files.map((file) => <option value={file} key={file}>{file}</option>)}
        </select></label>
        <button className="shell-button" type="button" disabled={working || fileChanged}
          onClick={() => { setNotice(''); setRefresh((stamp) => stamp + 1) }}>Обновить список</button>
      </div>
      {error && <p className="discover-error" role="alert">{error}</p>}
      {notice && <p className="shell-note" role="status">{notice}</p>}
      {!files.length && !error && <p className="shell-empty"><FileCode2 size={20} aria-hidden="true" />В папке config этого профиля нет файлов JSON или properties.</p>}
      {document && <>
        <label className="studio-panel__source"><span>{document.path}</span>
          <textarea value={source} spellCheck={false} autoCorrect="off" disabled={working} maxLength={524288}
            onChange={(event) => { setIntent(null); setSource(event.target.value) }} />
        </label>
        <div className="shell-inline">
          <button type="button" className="shell-button shell-button--primary" disabled={!fileChanged || working}
            onClick={() => setIntent('apply')}>Проверить и сохранить</button>
          {fileChanged && <button type="button" className="shell-button" disabled={working} onClick={() => { setSource(document.source); setIntent(null) }}>Отменить правки</button>}
          {document.backup !== null && <button type="button" className="shell-button" disabled={working || fileChanged}
            onClick={() => setIntent('restore')}>Восстановить снимок</button>}
        </div>
        {!!intent && <div className="discover-plan">
          <h3>{intent === 'apply' ? 'Сохранить изменения?' : 'Восстановить предыдущую версию?'}</h3>
          <div className="studio-panel__compare">
            <section><h4>Текущий файл</h4><pre>{document.source}</pre></section>
            <section><h4>{intent === 'apply' ? 'С правками' : 'Из снимка'}</h4>
              <pre>{intent === 'apply' ? source : document.backup}</pre></section>
          </div>
          <div className="shell-inline"><button type="button" className="shell-button shell-button--primary" disabled={working}
            onClick={() => { void apply() }}>Подтвердить</button>
            <button type="button" className="shell-button" disabled={working} onClick={() => setIntent(null)}>Закрыть</button></div>
        </div>}
      </>}
    </>}
  </section>
}

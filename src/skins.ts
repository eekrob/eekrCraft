import { listen } from '@tauri-apps/api/event'
import { useEffect, useState } from 'react'
import { command, desktop } from './desktop'

export type SkinModel = 'classic' | 'slim'
export type SkinEntry = { id: string; name: string; height: number; favorite: boolean }
export type SkinLibrary = { items: SkinEntry[]; selectedId: string | null; model: SkinModel; recent: string[] }

export const skinApi = {
  library: (accountId?: string) => command<SkinLibrary>('skin_library', { accountId: accountId || null }),
  import: () => command<string | null>('skin_import'),
  image: (id: string) => command<ArrayBuffer>('skin_image', { id }),
  select: (accountId: string, id: string | null, model: SkinModel) => command<void>('skin_select', { accountId, id, model }),
  favorite: (id: string, favorite: boolean) => command<void>('skin_favorite', { id, favorite }),
  remove: (id: string) => command<void>('skin_remove', { id }),
  onChange: (refresh: () => void) => listen('launcher-skin-changed', refresh),
}

export function useSkinImage(id?: string | null) {
  const [image, setImage] = useState<{ id: string; url: string } | null>(null)
  useEffect(() => {
    if (!id || !desktop.available) return
    let active = true
    let url: string | undefined
    void skinApi.image(id).then((bytes) => {
      if (!active) return
      url = URL.createObjectURL(new Blob([bytes], { type: 'image/png' }))
      setImage({ id, url })
    }, () => undefined)
    return () => {
      active = false
      if (url) URL.revokeObjectURL(url)
    }
  }, [id])
  return image?.id === id ? image?.url : undefined
}

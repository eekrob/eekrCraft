import { useEffect, useState } from 'react'
import { desktop } from './desktop'
import type { Settings } from './onboarding'

type Snapshot = Awaited<ReturnType<typeof desktop.gameInventory>>
type Result = { key: string; data: Snapshot | null; error: string | null }

export type GameInventoryStatus = {
  data: Snapshot | null
  loading: boolean
  error: string | null
  available: boolean
  refresh: () => void
}

export function useGameInventory({ minecraft, profiles, mods }: Settings['paths'], profileId: string | null, lastPlayedAt?: number | null): GameInventoryStatus {
  const [result, setResult] = useState<Result | null>(null)
  const [revision, setRevision] = useState(0)
  const key = JSON.stringify([minecraft, profiles, mods, profileId, lastPlayedAt, revision])
  const available = desktop.available

  useEffect(() => {
    if (!available) return
    let active = true
    void desktop.gameInventory().then((data) => {
      if (active) setResult({ key, data, error: null })
    }, (failure: unknown) => {
      if (active) setResult({ key, data: null, error: failure instanceof Error ? failure.message : String(failure) })
    })
    return () => { active = false }
  }, [available, key])

  const current = result?.key === key ? result : null
  return {
    data: current?.data ?? null,
    loading: available && current === null,
    error: current?.error ?? null,
    available,
    refresh: () => setRevision((value) => value + 1),
  }
}

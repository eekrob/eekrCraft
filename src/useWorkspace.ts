import { useCallback, useEffect, useRef, useState } from 'react'
import { desktop } from './desktop'
import { defaultPaths, recommendedSettings } from './onboarding'
import type { Account, Profile, Settings } from './onboarding'

export type Workspace = Awaited<ReturnType<typeof desktop.state>>

export const previewWorkspace: Workspace = {
  settings: recommendedSettings, defaultPaths, completion: null, profiles: [], accounts: [], microsoftLoginAvailable: false,
  activeProfileId: null, components: [],
}

export function errorMessage(error: unknown): string {
  if (typeof error === 'string') return error
  if (error instanceof Error) return error.message
  return 'Не удалось выполнить операцию.'
}

export function useWorkspace(initial: Workspace) {
  const [workspace, setWorkspace] = useState(initial)
  const [settings, setSettings] = useState(initial.settings)
  const [settingsError, setSettingsError] = useState('')
  const draft = useRef(initial.settings)
  const currentWorkspace = useRef(initial)
  const lastSaved = useRef(initial.settings)
  const queue = useRef<Promise<void>>(Promise.resolve())
  const saving = useRef<Promise<void> | null>(null)

  const apply = useCallback((state: Workspace) => {
    currentWorkspace.current = state
    setWorkspace(state)
  }, [])

  const enqueue = useCallback(<T,>(task: () => Promise<T>) => {
    const operation = queue.current.then(task)
    queue.current = operation.then(() => undefined, () => undefined)
    return operation
  }, [])

  useEffect(() => {
    if (!desktop.available) return
    let active = true
    const subscription = desktop.onStateChanged(() => {
      if (active) void enqueue(async () => { const state = await desktop.state(); if (active) apply(state) }).catch(() => undefined)
    })
    return () => { active = false; void subscription.then((unsubscribe) => unsubscribe(), () => undefined) }
  }, [apply, enqueue])

  const flushSettings = useCallback(() => {
    if (saving.current) return saving.current
    const operation = enqueue(async () => {
      while (lastSaved.current !== draft.current) {
        const next = draft.current
        const result = desktop.available ? await desktop.saveSettings(next) : { ...currentWorkspace.current, settings: next }
        if (draft.current === next) {
          lastSaved.current = result.settings
          draft.current = result.settings
          setSettings(result.settings)
        } else {
          lastSaved.current = next
        }
        apply(result)
      }
      setSettingsError('')
    })
    saving.current = operation
    void operation.then(() => {
      saving.current = null
    }, (error: unknown) => {
      saving.current = null
      setSettingsError(errorMessage(error))
    })
    return operation
  }, [apply, enqueue])

  const updateSettings = useCallback((patch: Partial<Settings>) => {
    const next = { ...draft.current, ...patch }
    draft.current = next
    setSettings(next)
    void flushSettings()
  }, [flushSettings])

  const mutate = useCallback((operation: (current: Workspace) => Promise<Workspace>) => enqueue(async () => {
    apply(await operation(currentWorkspace.current))
  }), [apply, enqueue])

  const complete = useCallback(async (account: Account, profile: Profile | null) => {
    await flushSettings()
    await mutate(async (current) => {
      if (desktop.available) return desktop.completeFirstRun(account, profile)
      const local = profile && { id: crypto.randomUUID(), ...profile }
      return {
        ...current, completion: { account, profile }, accounts: [account], activeProfileId: local?.id ?? null,
        profiles: local ? [...current.profiles, local] : current.profiles,
      }
    })
  }, [flushSettings, mutate])

  const reset = useCallback(() => mutate(async (current) => desktop.available
    ? desktop.resetFirstRun() : { ...current, completion: null }), [mutate])

  const saveProfile = useCallback((id: string | null, profile: Profile) => mutate(async (current) => {
    if (desktop.available) return desktop.saveProfile(id, profile)
    const next = { id: id ?? crypto.randomUUID(), ...profile }
    return { ...current, activeProfileId: current.activeProfileId ?? next.id,
      profiles: id ? current.profiles.map((item) => item.id === id ? next : item) : [...current.profiles, next] }
  }), [mutate])

  const selectProfile = useCallback((id: string) => mutate(async (current) => desktop.available
    ? desktop.selectProfile(id) : { ...current, activeProfileId: id }), [mutate])

  const deleteProfile = useCallback((id: string) => mutate(async (current) => {
    if (desktop.available) return desktop.deleteProfile(id)
    const profiles = current.profiles.filter((item) => item.id !== id)
    return { ...current, profiles, activeProfileId: current.activeProfileId === id ? profiles[0]?.id ?? null : current.activeProfileId }
  }), [mutate])

  return { workspace, settings, settingsError, updateSettings, flushSettings, complete, reset, saveProfile, selectProfile, deleteProfile }
}

export function useInitialWorkspace() {
  const [workspace, setWorkspace] = useState<Workspace | null>(() => desktop.available ? null : previewWorkspace)
  const [error, setError] = useState('')
  const [attempt, setAttempt] = useState(0)
  const retry = useCallback(() => {
    setError('')
    setAttempt((value) => value + 1)
  }, [])
  useEffect(() => {
    if (!desktop.available) return
    let active = true
    void desktop.state().then((state) => {
      if (active) setWorkspace(state)
    }, (failure: unknown) => {
      if (active) setError(errorMessage(failure))
    })
    return () => { active = false }
  }, [attempt])
  return { workspace, error, retry }
}

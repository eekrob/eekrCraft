import { createContext, useCallback, useContext, useMemo, useRef, useState } from 'react'
import type { ReactNode } from 'react'
import { desktop } from './desktop'
import type { JavaDiscoveryProgress } from './desktop'
import { defaultPaths } from './onboarding'
import type { Settings } from './onboarding'
import { errorMessage } from './useWorkspace'

type Hardware = Awaited<ReturnType<typeof desktop.hardware>>
type Installations = Awaited<ReturnType<typeof desktop.discoverJava>>
type Result<T> = { value?: T; loading?: boolean; error?: string }
const nativeRequired = 'Эта функция доступна в десктопном приложении.'

function useSystemRequest<T>(request: () => Promise<T>) {
  const [result, setResult] = useState<Result<T>>({})
  const checked = useRef(false)
  const inFlight = useRef(false)
  const read = useCallback((force = false) => {
    if (inFlight.current || (checked.current && !force)) return
    checked.current = true
    if (!desktop.available) {
      setResult({ error: nativeRequired })
      return
    }
    inFlight.current = true
    setResult((previous) => ({ value: previous.value, loading: true }))
    void request().then((value) => {
      inFlight.current = false
      setResult({ value })
    }, (failure: unknown) => {
      inFlight.current = false
      setResult((previous) => ({ value: previous.value, error: errorMessage(failure) }))
    })
  }, [request])
  return [result, read] as const
}

const SystemPreferences = createContext<{
  defaultPaths: Settings['paths']
  hardware: Result<Hardware>
  readHardware: (force?: boolean) => void
  java: Result<Installations>
  javaProgress: JavaDiscoveryProgress | null
  readJava: (force?: boolean) => void
}>({ defaultPaths, hardware: {}, readHardware: () => {}, java: {}, javaProgress: null, readJava: () => {} })

export function SystemPreferencesProvider({ defaultPaths: paths, children }: { defaultPaths: Settings['paths']; children: ReactNode }) {
  const [hardware, readHardware] = useSystemRequest(desktop.hardware)
  const [javaProgress, setJavaProgress] = useState<JavaDiscoveryProgress | null>(null)
  const findJava = useCallback(() => {
    setJavaProgress(null)
    return desktop.discoverJava(setJavaProgress)
  }, [])
  const [java, readJava] = useSystemRequest(findJava)
  const preferences = useMemo(() => ({ defaultPaths: paths, hardware, readHardware, java, javaProgress, readJava }),
    [paths, hardware, readHardware, java, javaProgress, readJava])
  return <SystemPreferences.Provider value={preferences}>{children}</SystemPreferences.Provider>
}

export function useSystemPreferences() {
  return useContext(SystemPreferences)
}

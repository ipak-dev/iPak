import { useEffect, useRef, useState } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { isDesktop } from '../lib/bridge'
export interface PythonInterpreter { path: string; version: string; source: string; pip: boolean }
export interface PythonSelection { interpreters: PythonInterpreter[]; selected: string | null }
export function usePythonSelection(project?: string, provider?: string, enabled = true, onChanged?: () => void) {
  const [data, setData] = useState<PythonSelection | null>(null)
  const [loading, setLoading] = useState(false)
  const [pending, setPending] = useState(false)
  const [pipError, setPipError] = useState(false)
  const [installingPip, setInstallingPip] = useState(false)
  const [error, setError] = useState(false)
  const currentScope = useRef('')
  currentScope.current = JSON.stringify([project, provider])
  const scope = { project: project || null, provider: provider || null }
  useEffect(() => {
    if (!isDesktop || !enabled) return
    let stale = false; setData(null); setLoading(true); setPending(false); setError(false)
    void invoke<PythonSelection>('get_python_interpreters', scope).then(result => {
      if (!stale && Array.isArray(result?.interpreters)) setData(result)
    }).catch(() => { if (!stale) setError(true) }).finally(() => { if (!stale) setLoading(false) })
    return () => { stale = true }
  }, [project, provider, enabled])
  async function choose(path: string) {
    if (pending || !data?.interpreters.some(item => item.path === path)) return
    const requestedScope = currentScope.current
    setPending(true); setError(false)
    try { const result = await invoke<PythonSelection>('select_python_interpreter', { ...scope, path }); if (requestedScope === currentScope.current) { setData(result); onChanged?.() } }
    catch { if (requestedScope === currentScope.current) setError(true) } finally { if (requestedScope === currentScope.current) setPending(false) }
  }
  async function refresh() {
    const requestedScope = currentScope.current
    setLoading(true); setError(false)
    try { const result = await invoke<PythonSelection>('get_python_interpreters', { ...scope, force: true }); if (requestedScope === currentScope.current && Array.isArray(result?.interpreters)) { setData(result); if (result.selected !== data?.selected) onChanged?.() } }
    catch { if (requestedScope === currentScope.current) setError(true) } finally { if (requestedScope === currentScope.current) setLoading(false) }
  }
  async function installPip() {
    if (pending || installingPip || !data?.selected) return
    const requestedScope = currentScope.current
    setPending(true); setInstallingPip(true); setPipError(false)
    try {
      const id = await invoke<number>('install_python_pip', { ...scope, path: data.selected })
      for (;;) {
        const op = await invoke<{ id: number; status: string } | null>('get_operation')
        if (!op || op.id !== id) throw Error('Operation unavailable')
        if (!['running','cancelling'].includes(op.status)) {
          const result = await invoke<PythonSelection>('get_python_interpreters', { ...scope, force: true })
          if (requestedScope === currentScope.current) { setData(result); onChanged?.() }
          if (op.status !== 'succeeded' || !result.interpreters.find(item => item.path === result.selected)?.pip) throw Error('pip was not installed')
          break
        }
        await new Promise(resolve => setTimeout(resolve, 500))
      }
    } catch { if (requestedScope === currentScope.current) setPipError(true) }
    finally { setInstallingPip(false); if (requestedScope === currentScope.current) setPending(false) }
  }
  return { data, loading, pending, error, pipError, installingPip, choose, refresh, installPip }
}

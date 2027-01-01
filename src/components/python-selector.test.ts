// @vitest-environment jsdom
import { act, createElement } from 'react'
import { createRoot } from 'react-dom/client'
import { expect, it, vi } from 'vitest'
import { PythonSelector } from './python-selector'
import { usePythonSelection, type PythonSelection } from '../hooks/use-python-selection'
const mocks = vi.hoisted(() => ({ invoke: vi.fn() }))
vi.mock('@tauri-apps/api/core', () => ({ invoke: mocks.invoke }))
vi.mock('../lib/bridge', () => ({ isDesktop: true }))
const interpreter = (version: string) => ({ path: `/python/${version}`, version, source: 'Python', pip: true })
for (const count of [1, 2]) it(`shows a Python selector only for multiple interpreters (${count} installed)`, async () => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  const interpreters = ['3.12', '3.9'].slice(0,count).map(interpreter)
  const data: PythonSelection = { interpreters, selected: interpreters[0].path }
  mocks.invoke.mockReset().mockImplementation(async (command, args) => command === 'select_python_interpreter' ? { ...data, selected: args.path } : data)
  function Fixture() { const selection = usePythonSelection('project-1','uv'); return createElement(PythonSelector, { selection }) }
  const host=document.createElement('div'); const root=createRoot(host)
  try {
    await act(async()=>root.render(createElement(Fixture)))
    const select=host.querySelector('select')
    expect(!!select).toBe(count>1)
    if(select) {
      await act(async()=> { select.value=interpreters[1].path; select.dispatchEvent(new Event('change',{bubbles:true})) })
      expect(mocks.invoke).toHaveBeenCalledWith('select_python_interpreter',{project:'project-1',provider:'uv',path:interpreters[1].path})
      expect(select.value).toBe(interpreters[1].path)
    } else expect(host.textContent).toContain('Python 3.12')
  } finally { await act(async()=>root.unmount()) }
})

it('shows compact version labels and installs pip only after the user clicks', async () => {
  Object.assign(globalThis, { IS_REACT_ACT_ENVIRONMENT: true })
  const item = { ...interpreter('3.12'), path: '/very/long/private/python3.12', pip: false }
  let installed = false
  mocks.invoke.mockReset().mockImplementation(async command => {
    if (command === 'install_python_pip') { installed = true; return 42 }
    if (command === 'get_operation') return { id: 42, status: 'succeeded' }
    return { interpreters: [{ ...item, pip: installed }], selected: item.path }
  })
  function Fixture() { const selection = usePythonSelection(); return createElement(PythonSelector, { selection }) }
  const host = document.createElement('div'); const root = createRoot(host)
  try {
    await act(async () => root.render(createElement(Fixture)))
    expect(host.textContent).not.toContain(item.path)
    expect(host.textContent).toContain('pip is not installed for your selected Python 3.12.')
    expect(installed).toBe(false)
    await act(async () => [...host.querySelectorAll('button')].find(b => b.textContent === 'Install pip')!.click())
    expect(mocks.invoke).toHaveBeenCalledWith('install_python_pip', { project: null, provider: null, path: item.path })
    expect(host.textContent).not.toContain('pip is not installed')
  } finally { await act(async () => root.unmount()) }
})

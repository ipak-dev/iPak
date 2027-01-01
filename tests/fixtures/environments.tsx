import { createRoot } from 'react-dom/client'
import '../../src/lib/i18n'
import '../../src/styles.css'
import { workspaceStorage } from '../../src/lib/workspace-storage'
import { PythonWorkspace } from '../../src/components/python-workspace'
document.documentElement.dataset.theme = new URLSearchParams(location.search).get('theme') || 'dark'
await workspaceStorage.initialize()
createRoot(document.getElementById('root')!).render(<main className="workspace-content"><PythonWorkspace busy={false} revision={0} onStarted={async () => {}} /></main>)

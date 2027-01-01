import { useTranslation } from 'react-i18next'
import { Button } from './ui/button'
import { RefreshCw } from 'lucide-react'
import { t } from '../lib/i18n'
import type { usePythonSelection } from '../hooks/use-python-selection'
export function PythonSelector({ selection, disabled = false }: { selection: ReturnType<typeof usePythonSelection>; disabled?: boolean }) {
  useTranslation()
  const items = selection.data?.interpreters || []
  const selected = items.find(item => item.path === selection.data?.selected)
  return <div className="python-interpreter-control">
    {items.length > 1 && <label>{t('python.interpreter.label')}<select aria-label={t('python.interpreter.label')} disabled={disabled || selection.loading || selection.pending} value={selection.data?.selected || ''} onChange={e => void selection.choose(e.target.value)}>{items.map(item => <option key={item.path} value={item.path}>{t("python.interpreter.single", { version: item.version })}</option>)}</select></label>}
    {items.length === 1 && <p className="python-interpreter-single">{t("python.interpreter.single", { version: items[0].version })}</p>}
    <button className="icon-button" type="button" aria-label={t('python.interpreter.refresh')} title={t('python.interpreter.refresh')} disabled={disabled || selection.loading || selection.pending} onClick={() => void selection.refresh()}><RefreshCw size={14} className={selection.loading ? 'spin' : ''} /></button>
    {selected && !selected.pip && <div className="python-pip-notice" role="status"><p>{t('python.interpreter.missingPip', { version: selected.version })}</p><Button size="sm" disabled={disabled || selection.pending || selection.loading} onClick={() => void selection.installPip()}>{t(selection.installingPip ? 'python.interpreter.installingPip' : 'python.interpreter.installPip')}</Button></div>}
    {selection.pipError && <p className="manager-error" role="alert">{t('python.interpreter.pipFailed')}</p>}
    {selection.error && <p className="manager-error">{t('python.interpreter.error')}</p>}
  </div>
}

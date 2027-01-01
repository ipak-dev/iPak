import type { TranslationKey } from './translation-types'
interface ProviderTools { pythonAvailable: boolean; uvAvailable?: boolean }
export const environmentProviders = [
  { id: 'venv', label: 'environments.provider.venvName', installManager: 'pip', available: (tools: ProviderTools) => tools.pythonAvailable },
  { id: 'uv', label: 'environments.provider.uvName', installManager: 'uv', available: (tools: ProviderTools) => !!tools.uvAvailable },
] as const satisfies readonly { id: string; label: TranslationKey; installManager: string; available: (tools: ProviderTools) => boolean }[]
export type EnvironmentProviderId = typeof environmentProviders[number]['id']
export const isEnvironmentManager = (id: string) => environmentProviders.some(provider => provider.id === id)

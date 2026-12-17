import { computed, reactive, ref } from 'vue';
import { tauriApi, type AiProviderView } from '../api/tauri';

const providers = ref<AiProviderView[]>([]);
const loadingProviders = ref(false);
const modelsByProvider = reactive<Record<number, string[]>>({});
const loadingModelsByProvider = reactive<Record<number, boolean>>({});
let initialized = false;

export function supportsModelPicker(providerType?: string | null): boolean {
  return providerType === 'openai_api' || providerType === 'claude_code' || providerType === 'codex';
}

export const activeProvider = computed<AiProviderView | null>(() => {
  return providers.value.find((p) => p.active) || providers.value[0] || null;
});

export async function refreshProviders(): Promise<AiProviderView[]> {
  loadingProviders.value = true;
  try {
    providers.value = await tauriApi.listAiProviders();
    initialized = true;
    return providers.value;
  } finally {
    loadingProviders.value = false;
  }
}

export async function ensureProvidersLoaded(): Promise<AiProviderView[]> {
  if (!initialized && !loadingProviders.value) {
    try {
      return await refreshProviders();
    } catch {
      return providers.value;
    }
  }
  return providers.value;
}

export async function fetchModelsForProvider(providerId: number, force = false): Promise<string[]> {
  if (!force && modelsByProvider[providerId]?.length) {
    return modelsByProvider[providerId];
  }
  if (loadingModelsByProvider[providerId]) {
    return modelsByProvider[providerId] || [];
  }
  loadingModelsByProvider[providerId] = true;
  try {
    const target = providers.value.find((p) => p.id === providerId);
    const list = await tauriApi.fetchAiProviderModels({
      id: providerId,
      providerType: target?.providerType,
    });
    modelsByProvider[providerId] = list;
    return list;
  } finally {
    loadingModelsByProvider[providerId] = false;
  }
}

export async function switchProviderOrModel(providerId: number, modelName?: string): Promise<AiProviderView> {
  const updated = await tauriApi.switchActiveProviderModel(providerId, modelName ?? null);
  await refreshProviders();
  return updated;
}

export function useAiProviderStore() {
  return {
    providers,
    activeProvider,
    loadingProviders,
    modelsByProvider,
    loadingModelsByProvider,
    refreshProviders,
    ensureProvidersLoaded,
    fetchModelsForProvider,
    switchProviderOrModel,
    supportsModelPicker,
  };
}

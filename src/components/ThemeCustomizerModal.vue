<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue';
import { ElMessage, ElMessageBox } from 'element-plus';
import { Check, Delete, Plus, RefreshLeft } from '@element-plus/icons-vue';
import {
  BUILTIN_THEMES,
  applyThemeToDocument,
  deleteCustomTheme,
  getActiveTheme,
  listAllThemes,
  resetToDefaultTheme,
  sanitizeThemePalette,
  setActiveTheme,
  upsertCustomTheme,
  type ThemePalette,
} from '../utils/themeStore';

const props = defineProps<{
  modelValue: boolean;
}>();

const emit = defineEmits<{
  (e: 'update:modelValue', v: boolean): void;
  (e: 'theme-changed', theme: ThemePalette): void;
}>();

const visible = computed({
  get: () => props.modelValue,
  set: (v: boolean) => emit('update:modelValue', v),
});

const activeTab = ref<'presets' | 'custom'>('presets');
const themes = ref<ThemePalette[]>(listAllThemes());
const activeThemeId = ref<string>(getActiveTheme().id);

const draft = ref<ThemePalette>(createDraftFromTheme(getActiveTheme()));

function createDraftFromTheme(t: ThemePalette): ThemePalette {
  return {
    ...t,
    id: t.builtIn ? '' : t.id,
    name: t.builtIn ? `${t.name.replace(/（默认）/, '')} · 自定义` : t.name,
    builtIn: false,
  };
}

function reloadThemes() {
  themes.value = listAllThemes();
  activeThemeId.value = getActiveTheme().id;
}

watch(
  () => props.modelValue,
  (open) => {
    if (open) {
      reloadThemes();
      draft.value = createDraftFromTheme(getActiveTheme());
    }
  },
);

watch(activeTab, (tab) => {
  if (tab === 'presets') {
    applyThemeToDocument(getActiveTheme());
  }
});

onBeforeUnmount(() => {
  applyThemeToDocument(getActiveTheme());
});

function selectTheme(theme: ThemePalette) {
  const applied = setActiveTheme(theme.id);
  applyThemeToDocument(applied);
  reloadThemes();
  emit('theme-changed', applied);
  ElMessage.success(`已切换主题：${applied.name}`);
}

function startEditCustom(theme: ThemePalette) {
  draft.value = createDraftFromTheme(theme);
  activeTab.value = 'custom';
}

function previewDraftLive() {
  const clean = sanitizeThemePalette(draft.value);
  applyThemeToDocument(clean);
}

function saveCustomTheme() {
  if (!draft.value.name.trim()) {
    ElMessage.warning('请填写主题名称');
    return;
  }
  const { saved } = upsertCustomTheme(draft.value);
  applyThemeToDocument(saved);
  reloadThemes();
  draft.value = createDraftFromTheme(saved);
  activeTab.value = 'presets';
  emit('theme-changed', saved);
  ElMessage.success(`已保存并启用自定义主题「${saved.name}」`);
}

async function removeCustomTheme(theme: ThemePalette) {
  try {
    await ElMessageBox.confirm(`确认删除自定义主题「${theme.name}」吗？`, '删除主题', {
      type: 'warning',
      confirmButtonText: '确认删除',
      cancelButtonText: '取消',
      confirmButtonClass: 'el-button--danger',
    });
    deleteCustomTheme(theme.id);
    const active = getActiveTheme();
    applyThemeToDocument(active);
    reloadThemes();
    emit('theme-changed', active);
    ElMessage.success(`已删除主题「${theme.name}」`);
  } catch {
    // cancelled
  }
}

function restoreDefaultTheme() {
  const def = resetToDefaultTheme();
  applyThemeToDocument(def);
  reloadThemes();
  draft.value = createDraftFromTheme(def);
  emit('theme-changed', def);
  ElMessage.success('已恢复默认「护眼钢蓝」主题');
}

function cancelAndRestoreActive() {
  applyThemeToDocument(getActiveTheme());
  visible.value = false;
}

async function copyThemeJson() {
  try {
    const clean = sanitizeThemePalette(draft.value);
    await navigator.clipboard.writeText(JSON.stringify(clean, null, 2));
    ElMessage.success('已复制当前主题 JSON 配置');
  } catch {
    ElMessage.warning('复制失败，请检查剪贴板权限');
  }
}

async function importThemeFromJson() {
  try {
    const { value } = await ElMessageBox.prompt('粘贴主题 JSON 配置：', '导入自定义主题', {
      confirmButtonText: '导入并应用',
      cancelButtonText: '取消',
      inputType: 'textarea',
      inputPlaceholder: '{"name":"我的主题","primary":"#2B7A62","pageBg":"#F2F7F5",...}',
    });
    const rawParsed: unknown = JSON.parse(value);
    if (!rawParsed || typeof rawParsed !== 'object' || Array.isArray(rawParsed)) {
      ElMessage.error('主题配置必须是 JSON 对象');
      return;
    }
    const parsed = rawParsed as Partial<ThemePalette>;
    if (!parsed.name && !parsed.primary && !parsed.pageBg) {
      ElMessage.error('主题 JSON 缺少必要字段（至少包含 name、primary 或 pageBg）');
      return;
    }
    const clean = sanitizeThemePalette({ ...parsed, id: '', builtIn: false });
    const { saved } = upsertCustomTheme({ ...clean, id: '', builtIn: false });
    setActiveTheme(saved.id);
    applyThemeToDocument(saved);
    reloadThemes();
    draft.value = createDraftFromTheme(saved);
    emit('theme-changed', saved);
    ElMessage.success(`已导入并应用主题「${saved.name}」`);
  } catch (err) {
    if (err !== 'cancel' && err !== 'close') {
      ElMessage.error('JSON 格式无效，无法导入主题');
    }
  }
}
</script>

<template>
  <el-dialog
    v-model="visible"
    title="主题切换与自定义外观"
    width="680px"
    :close-on-click-modal="true"
    @close="applyThemeToDocument(getActiveTheme())"
  >
    <el-tabs v-model="activeTab">
      <!-- Tab 1: 预设与已保存主题切换 -->
      <el-tab-pane label="主题切换" name="presets">
        <div class="space-y-4">
          <div class="flex items-center justify-between gap-2 text-xs text-slate-500">
            <span>点击卡片立即切换全站配色，所有预设均采用低饱和度护眼方案。</span>
            <div class="flex items-center gap-1.5 shrink-0">
              <el-button size="small" plain :icon="Plus" @click="activeTab = 'custom'">
                新建自定义主题
              </el-button>
              <el-button size="small" plain :icon="RefreshLeft" @click="restoreDefaultTheme">
                恢复默认
              </el-button>
            </div>
          </div>

          <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div
              v-for="theme in themes"
              :key="theme.id"
              class="rounded-xl border p-3.5 transition cursor-pointer flex flex-col justify-between gap-2.5"
              :class="
                activeThemeId === theme.id
                  ? 'border-[#336699] ring-1 ring-[#336699]/30 bg-slate-50/70'
                  : 'border-slate-200 hover:border-slate-300 bg-white'
              "
              @click="selectTheme(theme)"
            >
              <div class="flex items-start justify-between gap-2">
                <div class="min-w-0">
                  <div class="flex items-center gap-1.5">
                    <span class="text-sm font-semibold text-slate-800 truncate">{{ theme.name }}</span>
                    <span
                      class="text-[10px] px-1.5 py-0.5 rounded bg-slate-100 text-slate-500 shrink-0"
                    >
                      {{ theme.isDark ? '深色' : '浅色' }}
                    </span>
                  </div>
                  <p class="text-[11.5px] text-slate-500 mt-1 mb-0 leading-relaxed">
                    {{ theme.description }}
                  </p>
                </div>
                <span
                  v-if="activeThemeId === theme.id"
                  class="w-5 h-5 rounded-full bg-[#336699] text-white flex items-center justify-center shrink-0"
                >
                  <el-icon :size="12"><Check /></el-icon>
                </span>
              </div>

              <!-- 迷你预览色板条 -->
              <div class="flex items-center justify-between gap-2 pt-1">
                <div class="flex items-center gap-1.5">
                  <span
                    class="w-5 h-5 rounded-md border border-black/10"
                    :style="{ backgroundColor: theme.primary }"
                    title="主强调色"
                  />
                  <span
                    class="w-5 h-5 rounded-md border border-black/10"
                    :style="{ backgroundColor: theme.pageBg }"
                    title="页面底色"
                  />
                  <span
                    class="w-5 h-5 rounded-md border border-black/10"
                    :style="{ backgroundColor: theme.surfaceBg }"
                    title="卡片表面色"
                  />
                  <span
                    class="w-5 h-5 rounded-md border border-black/10"
                    :style="{ backgroundColor: theme.textPrimary }"
                    title="主文字色"
                  />
                </div>
                <div class="flex items-center gap-1" @click.stop>
                  <el-button size="small" text @click="startEditCustom(theme)">基于此定制</el-button>
                  <el-button
                    v-if="!theme.builtIn"
                    size="small"
                    text
                    type="danger"
                    :icon="Delete"
                    @click="removeCustomTheme(theme)"
                  />
                </div>
              </div>
            </div>
          </div>
        </div>
      </el-tab-pane>

      <!-- Tab 2: 自定义主题编辑器 -->
      <el-tab-pane label="自定义主题" name="custom">
        <div class="space-y-4">
          <!-- 实时迷你预览卡 -->
          <div
            class="rounded-xl p-4 border transition"
            :style="{
              backgroundColor: draft.pageBg,
              borderColor: draft.borderColor,
              color: draft.textPrimary,
              borderRadius: `${draft.radius}px`,
            }"
          >
            <div class="flex items-center justify-between gap-3">
              <div>
                <div class="text-sm font-bold" :style="{ color: draft.textPrimary }">
                  {{ draft.name || '未命名自定义主题' }}
                </div>
                <div class="text-xs opacity-75 mt-0.5">
                  实时预览：圆角 {{ draft.radius }}px · 字号 {{ draft.fontScale }}% · {{ draft.isDark ? '深色夜读' : '浅色护眼' }}
                </div>
              </div>
              <button
                type="button"
                class="px-3 py-1.5 text-xs font-medium text-white border-0"
                :style="{ backgroundColor: draft.primary, borderRadius: `${draft.radius}px` }"
              >
                主按钮样式
              </button>
            </div>
            <div
              class="mt-3 p-3 border text-xs"
              :style="{
                backgroundColor: draft.surfaceBg,
                borderColor: draft.borderColor,
                borderRadius: `${Math.max(4, draft.radius - 2)}px`,
              }"
            >
              这是一段模拟对话与知识库文档卡片的内容效果，可实时观察对比度与舒适度。
            </div>
          </div>

          <div class="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label class="block text-xs font-medium text-slate-600 mb-1">主题名称</label>
              <el-input v-model="draft.name" placeholder="例如：午夜钢蓝 / 抹茶护眼" maxlength="32" />
            </div>
            <div>
              <label class="block text-xs font-medium text-slate-600 mb-1">简介说明</label>
              <el-input v-model="draft.description" placeholder="简短描述这套配色的使用场景" maxlength="80" />
            </div>
          </div>

          <div class="grid grid-cols-2 sm:grid-cols-3 gap-3">
            <div class="rounded-lg border border-slate-200 p-2.5 flex items-center justify-between">
              <span class="text-xs text-slate-600">主强调色</span>
              <el-color-picker v-model="draft.primary" @change="previewDraftLive" />
            </div>
            <div class="rounded-lg border border-slate-200 p-2.5 flex items-center justify-between">
              <span class="text-xs text-slate-600">页面底色</span>
              <el-color-picker v-model="draft.pageBg" @change="previewDraftLive" />
            </div>
            <div class="rounded-lg border border-slate-200 p-2.5 flex items-center justify-between">
              <span class="text-xs text-slate-600">卡片底色</span>
              <el-color-picker v-model="draft.surfaceBg" @change="previewDraftLive" />
            </div>
            <div class="rounded-lg border border-slate-200 p-2.5 flex items-center justify-between">
              <span class="text-xs text-slate-600">侧栏底色</span>
              <el-color-picker v-model="draft.sidebarBg" @change="previewDraftLive" />
            </div>
            <div class="rounded-lg border border-slate-200 p-2.5 flex items-center justify-between">
              <span class="text-xs text-slate-600">主文字色</span>
              <el-color-picker v-model="draft.textPrimary" @change="previewDraftLive" />
            </div>
            <div class="rounded-lg border border-slate-200 p-2.5 flex items-center justify-between">
              <span class="text-xs text-slate-600">边框线色</span>
              <el-color-picker v-model="draft.borderColor" @change="previewDraftLive" />
            </div>
          </div>

          <div class="grid grid-cols-1 sm:grid-cols-3 gap-4 items-center pt-1">
            <div>
              <div class="flex items-center justify-between text-xs text-slate-600 mb-1">
                <span>圆角大小</span>
                <span class="font-mono">{{ draft.radius }}px</span>
              </div>
              <el-slider v-model="draft.radius" :min="4" :max="18" @change="previewDraftLive" />
            </div>
            <div>
              <div class="flex items-center justify-between text-xs text-slate-600 mb-1">
                <span>全局字号缩放</span>
                <span class="font-mono">{{ draft.fontScale }}%</span>
              </div>
              <el-slider v-model="draft.fontScale" :min="90" :max="115" @change="previewDraftLive" />
            </div>
            <div class="flex items-center justify-between rounded-lg border border-slate-200 px-3 py-2">
              <span class="text-xs text-slate-600">深色模式适配</span>
              <el-switch v-model="draft.isDark" @change="previewDraftLive" />
            </div>
          </div>

          <div class="flex flex-wrap items-center justify-between gap-2 pt-2 border-t border-slate-100">
            <div class="flex items-center gap-2">
              <el-button size="small" plain @click="copyThemeJson">导出 JSON</el-button>
              <el-button size="small" plain @click="importThemeFromJson">导入 JSON</el-button>
              <el-button size="small" plain @click="previewDraftLive">实时预览</el-button>
            </div>
            <div class="flex items-center gap-2">
              <el-button size="small" @click="cancelAndRestoreActive">取消</el-button>
              <el-button size="small" type="primary" @click="saveCustomTheme">保存并应用</el-button>
            </div>
          </div>
        </div>
      </el-tab-pane>
    </el-tabs>
  </el-dialog>
</template>

<script setup lang="ts">
// Top chrome: editable/theme toggles, the file workflow (打开 via the
// SDK's pickMarkdownFile, 保存 / 另存为 / 自动保存 toggle), url loading,
// drop zone. (The three-state mode selector + formatting buttons live in
// Toolbar.vue beneath this bar.)
import { ref } from 'vue';
import type { useRmark } from '../composables/useRmark';
import { applyHostTheme } from '../lib/hostTheme';
import { loadRequestToText } from '../lib/loadSource';

const props = defineProps<{ rmark: ReturnType<typeof useRmark> }>();
const emit = defineEmits<{ loaded: [name: string]; loadError: [message: string] }>();

const theme = ref<'light' | 'dark'>('light');
const urlInput = ref('');
const toast = ref('');
let toastTimer: number | undefined;

function showToast(msg: string): void {
  toast.value = msg;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    toast.value = '';
  }, 3000);
}

function toastError(e: unknown): void {
  showToast(e instanceof Error ? e.message : String(e));
}

function toggleTheme(): void {
  theme.value = theme.value === 'light' ? 'dark' : 'light';
  props.rmark.setTheme(theme.value);
  applyHostTheme(theme.value);
}

async function openPicker(): Promise<void> {
  try {
    const name = await props.rmark.openFromPicker();
    if (name !== null) {
      emit('loaded', name);
    }
  } catch (e) {
    toastError(e);
  }
}

/** The 保存/另存为 feedback: on the no-API download fallback the user
 * must be told — a copy was downloaded, nothing was saved in place. */
function notifySaved(r: { how: 'written' | 'downloaded'; name: string }): void {
  if (r.how === 'downloaded') {
    showToast(`浏览器不支持原位保存，已下载副本：${r.name}`);
  }
}

async function save(): Promise<void> {
  try {
    const result = await props.rmark.saveFile();
    if (result) {
      notifySaved(result);
    }
  } catch (e) {
    toastError(e);
  }
}

async function saveAs(): Promise<void> {
  try {
    const result = await props.rmark.saveFileAs();
    if (result) {
      notifySaved(result);
      emit('loaded', result.name);
    }
  } catch (e) {
    toastError(e);
  }
}

/** 导出 PDF (Plan G task 6): the composable downloads the bytes; the
 * toast names the file, and errors (a /view build without exportPdf
 * included) surface like any other. */
async function exportPdf(): Promise<void> {
  try {
    const name = await props.rmark.exportPdf();
    if (name !== null) {
      showToast(`已导出 ${name}`);
    }
  } catch (e) {
    toastError(e);
  }
}

async function loadUrl(): Promise<void> {
  const url = urlInput.value.trim();
  if (!url) {
    return;
  }
  try {
    const { name, text, bom } = await loadRequestToText({ kind: 'url', url });
    await props.rmark.load(text);
    props.rmark.recordLoaded(null, name, bom);
    emit('loaded', name);
  } catch (e) {
    showToast(e instanceof Error ? e.message : String(e));
    emit('loadError', e instanceof Error ? e.message : String(e));
  }
  urlInput.value = '';
}

defineExpose({ showToast, notifySaved, loadText: async (text: string, name: string, bom = false) => {
  await props.rmark.load(text);
  props.rmark.recordLoaded(null, name, bom);
  emit('loaded', name);
} });
</script>

<template>
  <header class="top-bar">
    <span class="brand">rmark</span>
    <button data-testid="editable-toggle" @click="rmark.toggleEditable()">
      {{ rmark.editable.value ? '只读' : '编辑' }}
    </button>
    <button data-testid="theme-toggle" @click="toggleTheme">
      {{ theme === 'light' ? 'Dark' : 'Light' }}
    </button>
    <button data-testid="file-open" title="打开 .md 文件（有句柄时可原位保存）" @click="openPicker">
      打开
    </button>
    <button data-testid="file-save" title="保存（无句柄时转为另存为）" @click="save">保存</button>
    <button data-testid="file-save-as" title="另存为…" @click="saveAs">另存为</button>
    <button
      data-testid="pdf-export"
      title="导出 PDF（A4，嵌入字体与已加载图片）"
      :disabled="rmark.exporting.value"
      @click="exportPdf"
    >
      导出 PDF
    </button>
    <button
      data-testid="autosave-toggle"
      title="编辑后 800 ms 防抖自动保存（仅在有句柄时写入）"
      @click="rmark.setAutoSave(!rmark.autoSave.value)"
    >
      自动保存:{{ rmark.autoSave.value ? '开' : '关' }}
    </button>
    <form class="url-form" @submit.prevent="loadUrl">
      <input
        v-model="urlInput"
        data-testid="url-input"
        type="url"
        placeholder="Load .md from URL…"
      />
      <button type="submit">Load</button>
    </form>
    <Transition name="toast">
      <div v-if="toast" class="toast">{{ toast }}</div>
    </Transition>
  </header>
</template>

<style scoped>
.top-bar {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 8px 12px;
  border-bottom: 1px solid var(--border);
  background: var(--bg-chrome);
  position: relative;
}

.brand {
  font-weight: 700;
  margin-right: 8px;
  color: var(--accent);
}

button {
  padding: 4px 12px;
  border: 1px solid var(--border);
  border-radius: 6px;
  background: var(--bg);
  color: var(--fg);
  cursor: pointer;
  font-size: 13px;
}

button:hover {
  border-color: var(--accent);
}

.url-form {
  display: flex;
  gap: 4px;
  margin-left: auto;
}

.url-form input {
  width: 260px;
  padding: 4px 8px;
  border: 1px solid var(--border);
  border-radius: 6px;
  background: var(--bg);
  color: var(--fg);
}

.toast {
  position: absolute;
  top: 100%;
  right: 12px;
  margin-top: 6px;
  padding: 6px 12px;
  border-radius: 6px;
  background: var(--danger);
  color: #fff;
  font-size: 13px;
  z-index: 20;
}

.toast-enter-active,
.toast-leave-active {
  transition: opacity 0.2s;
}

.toast-enter-from,
.toast-leave-to {
  opacity: 0;
}
</style>

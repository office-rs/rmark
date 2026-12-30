<script setup lang="ts">
// Top chrome: mode/theme toggles, open-file input, url loading, drop zone.
import { ref } from 'vue';
import type { useRmark } from '../composables/useRmark';
import { applyHostTheme } from '../lib/hostTheme';
import { loadRequestToText } from '../lib/loadSource';

const props = defineProps<{ rmark: ReturnType<typeof useRmark> }>();
const emit = defineEmits<{ loaded: [name: string]; loadError: [message: string] }>();

const theme = ref<'light' | 'dark'>('light');
const urlInput = ref('');
const fileInput = ref<HTMLInputElement | null>(null);
const toast = ref('');
let toastTimer: number | undefined;

function showToast(msg: string): void {
  toast.value = msg;
  clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => {
    toast.value = '';
  }, 3000);
}

function toggleMode(): void {
  props.rmark.toggleMode();
}

function toggleTheme(): void {
  theme.value = theme.value === 'light' ? 'dark' : 'light';
  props.rmark.setTheme(theme.value);
  applyHostTheme(theme.value);
}

function pickFile(): void {
  fileInput.value?.click();
}

async function onFileChosen(e: Event): Promise<void> {
  const input = e.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = '';
  if (!file) {
    return;
  }
  const text = await file.text();
  await props.rmark.load(text);
  emit('loaded', file.name);
}

async function loadUrl(): Promise<void> {
  const url = urlInput.value.trim();
  if (!url) {
    return;
  }
  try {
    const { name, text } = await loadRequestToText({ kind: 'url', url });
    await props.rmark.load(text);
    emit('loaded', name);
  } catch (e) {
    showToast(e instanceof Error ? e.message : String(e));
    emit('loadError', e instanceof Error ? e.message : String(e));
  }
  urlInput.value = '';
}

defineExpose({ showToast, loadText: async (text: string, name: string) => {
  await props.rmark.load(text);
  emit('loaded', name);
} });
</script>

<template>
  <header class="top-bar">
    <span class="brand">rmark</span>
    <button data-testid="mode-toggle" @click="toggleMode">
      {{ rmark.mode.value === 'source' ? 'Rendered' : 'Source' }}
    </button>
    <button data-testid="editable-toggle" @click="rmark.toggleEditable()">
      {{ rmark.editable.value ? '只读' : '编辑' }}
    </button>
    <button data-testid="theme-toggle" @click="toggleTheme">
      {{ theme === 'light' ? 'Dark' : 'Light' }}
    </button>
    <button @click="pickFile">Open .md</button>
    <input
      ref="fileInput"
      type="file"
      accept=".md,.markdown"
      style="display: none"
      @change="onFileChosen"
    />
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

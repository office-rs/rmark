<script setup lang="ts">
// Formatting toolbar (Plan E task 10): the transform buttons shared with
// the xilem/gpui hosts. Pressed states mirror the composable's `format`
// ref (initialized from formatState(), refreshed by onFormatChange);
// link/image pop a URL prompt before dispatching. The mode selector is
// three-state — live preview needs editing, so it disables read-only.
import { computed } from 'vue';
import type { useRmark } from '../composables/useRmark';
import {
  TABLE_ACTIONS,
  TOOLBAR_GROUPS,
  isActionActive,
  type ToolbarAction,
} from '../lib/toolbarActions';

const props = defineProps<{ rmark: ReturnType<typeof useRmark> }>();

const format = computed(() => props.rmark.format.value);
const editable = computed(() => props.rmark.editable.value);
const mode = computed(() => props.rmark.mode.value);
const inTable = computed(() => format.value?.inTable ?? false);

function active(action: ToolbarAction): boolean {
  return format.value !== null && isActionActive(format.value, action.id);
}

function run(action: ToolbarAction): void {
  props.rmark.transform(action.method, action.args);
}

/** link: prompt for the destination, then wrap the selection. */
function onLink(): void {
  const url = window.prompt('链接 URL（取消则不做）', 'https://');
  if (url !== null && url.trim()) {
    props.rmark.transform('link', { url: url.trim() });
  }
}

/** image: prompt for the url (alt stays empty in the reference host). */
function onImage(): void {
  const url = window.prompt('图片 URL（取消则不做）', '');
  if (url !== null && url.trim()) {
    props.rmark.transform('image', { url: url.trim() });
  }
}

function dispatch(action: ToolbarAction): void {
  if (action.id === 'link') {
    onLink();
  } else if (action.id === 'image') {
    onImage();
  } else {
    run(action);
  }
}

function setMode(next: 'rendered' | 'live-preview' | 'source'): void {
  props.rmark.setMode(next);
}
</script>

<template>
  <div class="toolbar">
    <span v-for="(group, gi) in TOOLBAR_GROUPS" :key="gi" class="group">
      <button
        v-for="action in group"
        :key="action.id"
        :class="{ active: active(action) }"
        :title="action.title"
        :aria-label="action.title"
        @click="dispatch(action)"
      >
        {{ action.label }}
      </button>
    </span>
    <span class="group">
      <button
        v-for="action in TABLE_ACTIONS"
        :key="action.id"
        :disabled="!inTable"
        :title="action.title"
        :aria-label="action.title"
        @click="run(action)"
      >
        {{ action.label }}
      </button>
    </span>
    <span class="group modes">
      <span class="mode-label">模式:</span>
      <button
        data-testid="mode-rendered"
        :class="{ active: mode === 'rendered' }"
        title="渲染模式"
        @click="setMode('rendered')"
      >
        渲染
      </button>
      <button
        data-testid="mode-live-preview"
        :class="{ active: mode === 'live-preview' }"
        :disabled="!editable"
        title="实时预览（需要可编辑）"
        @click="setMode('live-preview')"
      >
        实时预览
      </button>
      <button
        data-testid="mode-source"
        :class="{ active: mode === 'source' }"
        title="源码模式"
        @click="setMode('source')"
      >
        源码
      </button>
    </span>
  </div>
</template>

<style scoped>
.toolbar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 10px;
  padding: 4px 12px;
  border-bottom: 1px solid var(--border);
  background: var(--bg-chrome);
}

.group {
  display: flex;
  align-items: center;
  gap: 2px;
}

.group + .group::before {
  content: '';
  height: 16px;
  width: 1px;
  margin-right: 8px;
  background: var(--border);
}

.modes {
  margin-left: auto;
}

.mode-label {
  color: var(--fg-muted);
  font-size: 12px;
}

button {
  min-width: 26px;
  padding: 2px 7px;
  border: 1px solid transparent;
  border-radius: 5px;
  background: transparent;
  color: var(--fg);
  cursor: pointer;
  font-size: 12px;
  line-height: 1.5;
}

button:hover:not(:disabled) {
  border-color: var(--border);
  background: var(--hover);
}

button.active {
  border-color: var(--accent);
  background: var(--hover);
  color: var(--accent);
  font-weight: 600;
}

button:disabled {
  opacity: 0.4;
  cursor: default;
}
</style>

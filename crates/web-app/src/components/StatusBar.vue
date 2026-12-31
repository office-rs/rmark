<script setup lang="ts">
// Status chrome: file name + dirty dot + saved time, mode, revision,
// selection size, CPU-fallback badge, pending.
import { computed } from 'vue';
import type { useRmark } from '../composables/useRmark';

const props = defineProps<{ rmark: ReturnType<typeof useRmark> }>();

const MODE_LABELS = { rendered: '渲染', 'live-preview': '实时预览', source: '源码' } as const;
const modeLabel = computed(() => MODE_LABELS[props.rmark.mode.value]);
/** HH:MM of the last (auto)save; '' until a save happened. */
const savedLabel = computed(() => {
  const at = props.rmark.savedAt.value;
  if (!at) {
    return '';
  }
  const hh = String(at.getHours()).padStart(2, '0');
  const mm = String(at.getMinutes()).padStart(2, '0');
  return `${hh}:${mm}`;
});
</script>

<template>
  <footer class="status-bar">
    <span v-if="props.rmark.file.value" class="file-name" data-testid="status-file-name">
      {{ props.rmark.file.value.name }}
    </span>
    <span v-if="props.rmark.dirty.value" class="badge dirty" title="未保存（Ctrl+S 保存）">
      •
    </span>
    <span v-if="savedLabel" data-testid="status-saved-at">已保存 {{ savedLabel }}</span>
    <span>模式: {{ modeLabel }}</span>
    <span>rev {{ props.rmark.revision.value }}</span>
    <span>行 {{ props.rmark.caret.value.line }}:{{ props.rmark.caret.value.col }}</span>
    <span v-if="props.rmark.selectionLen.value > 0">
      {{ props.rmark.selectionLen.value }} chars selected
    </span>
    <span v-if="props.rmark.cpuFallback.value" class="badge cpu">CPU fallback</span>
    <span v-if="props.rmark.pending.value" class="badge pending">排版中…</span>
  </footer>
</template>

<style scoped>
.status-bar {
  display: flex;
  gap: 16px;
  align-items: center;
  padding: 4px 12px;
  border-top: 1px solid var(--border);
  background: var(--bg-chrome);
  color: var(--fg-muted);
  font-size: 12px;
}

.file-name {
  color: var(--fg);
  font-weight: 600;
  max-width: 32ch;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.badge {
  padding: 1px 8px;
  border-radius: 999px;
  font-size: 11px;
}

.badge.cpu {
  background: var(--warn-bg);
  color: var(--warn-fg);
}

.badge.dirty {
  background: var(--warn-bg);
  color: var(--warn-fg);
}

.badge.pending {
  background: var(--hover);
  color: var(--fg);
}
</style>

<script setup lang="ts">
// Status chrome: mode, revision, selection size, CPU-fallback badge,
// pending.
import { computed } from 'vue';
import type { useRmark } from '../composables/useRmark';

const props = defineProps<{ rmark: ReturnType<typeof useRmark> }>();

const MODE_LABELS = { rendered: '渲染', 'live-preview': '实时预览', source: '源码' } as const;
const modeLabel = computed(() => MODE_LABELS[props.rmark.mode.value]);
</script>

<template>
  <footer class="status-bar">
    <span>模式: {{ modeLabel }}</span>
    <span v-if="props.rmark.dirty.value" class="badge dirty" title="未保存（Ctrl+S 标记已保存）">
      • 未保存
    </span>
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

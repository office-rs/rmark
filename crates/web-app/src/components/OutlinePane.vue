<script setup lang="ts">
// The TOC side pane: nested headings, active highlight, click → scroll.
// The tree is flattened for rendering; the flat index IS the outline
// index `selectOutline` consumes.
import { computed } from 'vue';
import type { useRmark } from '../composables/useRmark';
import { buildOutlineTree, type OutlineNode } from '../lib/outlineTree';

const props = defineProps<{ rmark: ReturnType<typeof useRmark> }>();

interface FlatRow {
  depth: number;
  text: string;
  index: number;
}

const rows = computed<FlatRow[]>(() => {
  const out: FlatRow[] = [];
  let index = 0;
  const walk = (nodes: OutlineNode[], depth: number) => {
    for (const node of nodes) {
      out.push({ depth, text: node.item.text, index });
      index += 1;
      walk(node.children, depth + 1);
    }
  };
  walk(buildOutlineTree(props.rmark.outline.value), 0);
  return out;
});
</script>

<template>
  <aside class="outline-pane">
    <div class="outline-title">Outline</div>
    <nav v-if="rows.length > 0">
      <button
        v-for="row in rows"
        :key="row.index"
        class="outline-item"
        :class="{ active: rmark.active.value === row.index }"
        :style="{ paddingLeft: `${8 + row.depth * 16}px` }"
        @click="props.rmark.selectOutline(row.index)"
      >
        {{ row.text }}
      </button>
    </nav>
    <div v-else class="outline-empty">No headings</div>
  </aside>
</template>

<style scoped>
.outline-pane {
  width: 260px;
  flex: none;
  overflow-y: auto;
  border-right: 1px solid var(--border);
  background: var(--bg-chrome);
  padding: 12px 8px;
}

.outline-title {
  font-size: 12px;
  font-weight: 600;
  text-transform: uppercase;
  letter-spacing: 0.05em;
  color: var(--fg-muted);
  padding: 0 8px 8px;
}

.outline-item {
  display: block;
  width: 100%;
  text-align: left;
  border: 0;
  background: none;
  color: var(--fg);
  cursor: pointer;
  padding: 4px 8px;
  border-radius: 6px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.outline-item:hover {
  background: var(--hover);
}

.outline-item.active {
  color: var(--accent);
  font-weight: 600;
}

.outline-empty {
  color: var(--fg-muted);
  font-size: 13px;
  padding: 0 8px;
}
</style>

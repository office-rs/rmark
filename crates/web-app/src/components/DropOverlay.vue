<script setup lang="ts">
// Full-window drop overlay: shows while a .md is dragged, hands the file
// to the parent on drop.
import { onMounted, onUnmounted, ref } from 'vue';
import { droppedMarkdown } from '../lib/loadSource';

const emit = defineEmits<{ dropped: [file: File] }>();
const dragging = ref(false);
let dragDepth = 0;

function onEnter(e: DragEvent): void {
  e.preventDefault();
  dragDepth += 1;
  if (Array.from(e.dataTransfer?.types ?? []).includes('Files')) {
    dragging.value = true;
  }
}

function onOver(e: DragEvent): void {
  e.preventDefault();
}

async function onDrop(e: DragEvent): Promise<void> {
  e.preventDefault();
  dragDepth = 0;
  dragging.value = false;
  const file = droppedMarkdown(Array.from(e.dataTransfer?.files ?? []));
  if (file) {
    emit('dropped', file);
  }
}

function onLeave(): void {
  dragDepth = Math.max(0, dragDepth - 1);
  if (dragDepth === 0) {
    dragging.value = false;
  }
}

onMounted(() => {
  window.addEventListener('dragenter', onEnter);
  window.addEventListener('dragover', onOver);
  window.addEventListener('dragleave', onLeave);
  window.addEventListener('drop', onDrop);
});

onUnmounted(() => {
  window.removeEventListener('dragenter', onEnter);
  window.removeEventListener('dragover', onOver);
  window.removeEventListener('dragleave', onLeave);
  window.removeEventListener('drop', onDrop);
});
</script>

<template>
  <div v-if="dragging" class="drop-overlay">
    <div class="drop-card">Drop the .md to open it</div>
  </div>
</template>

<style scoped>
.drop-overlay {
  position: fixed;
  inset: 0;
  z-index: 100;
  display: flex;
  align-items: center;
  justify-content: center;
  background: color-mix(in srgb, var(--bg) 70%, transparent);
  backdrop-filter: blur(2px);
  pointer-events: none;
}

.drop-card {
  padding: 24px 48px;
  border: 2px dashed var(--accent);
  border-radius: 12px;
  background: var(--bg-chrome);
  color: var(--accent);
  font-size: 16px;
}
</style>

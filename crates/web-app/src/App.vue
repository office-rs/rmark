<script setup lang="ts">
// App chrome: TopBar + (OutlinePane | MarkdownView) + StatusBar + DropOverlay.
// Startup: resolveInitialLoad → loadRequestToText → loadSource; the file
// name lands in document.title. Ctrl+S marks the save point (real file
// persistence is Plan F); the title carries a • while dirty.
import { onMounted, onUnmounted, ref, watch } from 'vue';
import TopBar from './components/TopBar.vue';
import Toolbar from './components/Toolbar.vue';
import OutlinePane from './components/OutlinePane.vue';
import MarkdownView from './components/MarkdownView.vue';
import StatusBar from './components/StatusBar.vue';
import DropOverlay from './components/DropOverlay.vue';
import { useRmark } from './composables/useRmark';
import { applyHostTheme } from './lib/hostTheme';
import { loadRequestToText, resolveInitialLoad } from './lib/loadSource';

const rmark = useRmark();
const topBar = ref<InstanceType<typeof TopBar> | null>(null);
const docName = ref('rmark');

async function loadInto(text: string, name: string): Promise<void> {
  await rmark.load(text);
  docName.value = name;
  document.title = `${name} — rmark`;
}

async function onDropped(file: File): Promise<void> {
  await loadInto(await file.text(), file.name);
}

function onKeydown(e: KeyboardEvent): void {
  if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 's') {
    e.preventDefault();
    rmark.markSaved();
  }
}

onMounted(() => {
  window.addEventListener('keydown', onKeydown);
});

onUnmounted(() => {
  window.removeEventListener('keydown', onKeydown);
});

onMounted(async () => {
  applyHostTheme('light');
  try {
    // The viewer mounts in a child component; wait for its instance
    // before the initial load (otherwise load() no-ops on null).
    await rmark.whenReady;
    const req = resolveInitialLoad(location.search);
    const { name, text } = await loadRequestToText(req);
    await loadInto(text, name);
  } catch (e) {
    topBar.value?.showToast(e instanceof Error ? e.message : String(e));
  }
});

// The dirty dot rides the document title.
watch(
  () => [rmark.dirty.value, docName.value] as const,
  ([dirty, name]) => {
    document.title = dirty ? `• ${name} — rmark` : `${name} — rmark`;
  },
);
</script>

<template>
  <div class="app">
    <TopBar ref="topBar" :rmark="rmark" @loaded="docName = $event" />
    <Toolbar :rmark="rmark" />
    <div class="body">
      <OutlinePane :rmark="rmark" />
      <MarkdownView :instance="rmark" />
    </div>
    <StatusBar :rmark="rmark" />
    <DropOverlay @dropped="onDropped" />
  </div>
</template>

<style scoped>
.app {
  display: flex;
  flex-direction: column;
  height: 100vh;
}

.body {
  display: flex;
  flex: 1;
  min-height: 0;
}
</style>

<script setup lang="ts">
// App chrome: TopBar + (OutlinePane | MarkdownView) + StatusBar + DropOverlay.
// Startup: resolveInitialLoad → loadRequestToText → loadSource; the file
// name lands in document.title.
import { onMounted, ref } from 'vue';
import TopBar from './components/TopBar.vue';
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
</script>

<template>
  <div class="app">
    <TopBar ref="topBar" :rmark="rmark" @loaded="docName = $event" />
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

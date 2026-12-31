<script setup lang="ts">
// App chrome: TopBar + (OutlinePane | MarkdownView) + StatusBar + DropOverlay.
// Startup: resolveInitialLoad → loadRequestToText → loadSource; the file
// name lands in document.title. Ctrl+S runs the real save flow (Plan F:
// handle → write in place, none → 另存为); the title carries a • while
// dirty, and beforeunload asks the browser to confirm while dirty.
import { onMounted, onUnmounted, ref, watch } from 'vue';
import TopBar from './components/TopBar.vue';
import Toolbar from './components/Toolbar.vue';
import OutlinePane from './components/OutlinePane.vue';
import MarkdownView from './components/MarkdownView.vue';
import StatusBar from './components/StatusBar.vue';
import DropOverlay from './components/DropOverlay.vue';
import { useRmark } from './composables/useRmark';
import { applyHostTheme } from './lib/hostTheme';
import { loadRequestToText, readDroppedMarkdown, resolveInitialLoad } from './lib/loadSource';

const rmark = useRmark();
const topBar = ref<InstanceType<typeof TopBar> | null>(null);
const docName = ref('rmark');

function toastError(e: unknown): void {
  topBar.value?.showToast(e instanceof Error ? e.message : String(e));
}

async function loadInto(text: string, name: string, bom: boolean): Promise<void> {
  await rmark.load(text);
  rmark.recordLoaded(null, name, bom);
  docName.value = name;
  document.title = `${name} — rmark`;
}

async function onDropped(file: File): Promise<void> {
  try {
    // Bytes → decodeMarkdown: the BOM is recorded for the write-back
    // (Plan F task 7 — the dropped doc saves exactly as it arrived).
    const { name, text, bom } = await readDroppedMarkdown(file);
    await loadInto(text, name, bom);
  } catch (e) {
    toastError(e);
  }
}

async function onSave(): Promise<void> {
  try {
    const result = await rmark.saveFile();
    if (result) {
      // Download fallback (no File System Access API): tell the user a
      // copy was downloaded — same wording as the TopBar buttons.
      topBar.value?.notifySaved(result);
    }
  } catch (e) {
    toastError(e);
  }
}

function onKeydown(e: KeyboardEvent): void {
  if ((e.ctrlKey || e.metaKey) && !e.shiftKey && !e.altKey && e.key.toLowerCase() === 's') {
    e.preventDefault();
    void onSave();
  }
}

// Leave guard (Plan F task 7): the browser's own confirm while dirty.
function onBeforeUnload(e: BeforeUnloadEvent): void {
  if (rmark.dirty.value) {
    e.preventDefault();
  }
}

onMounted(() => {
  window.addEventListener('keydown', onKeydown);
  window.addEventListener('beforeunload', onBeforeUnload);
});

onUnmounted(() => {
  window.removeEventListener('keydown', onKeydown);
  window.removeEventListener('beforeunload', onBeforeUnload);
});

onMounted(async () => {
  applyHostTheme('light');
  try {
    // The viewer mounts in a child component; wait for its instance
    // before the initial load (otherwise load() no-ops on null).
    await rmark.whenReady;
    const req = resolveInitialLoad(location.search);
    const { name, text, bom } = await loadRequestToText(req);
    await loadInto(text, name, bom);
  } catch (e) {
    toastError(e);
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

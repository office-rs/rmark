<script setup lang="ts">
// The canvas host: mounts the Rmark instance into a flex-filling div and
// tracks the pointer for the copy-code affordance (the host owns DOM
// listeners on top of the canvas — the SDK owns the canvas's own events).
import { onMounted, ref, watch } from 'vue';
import CopyCodeButton from './CopyCodeButton.vue';
import { useRmark } from '../composables/useRmark';

const props = defineProps<{
  instance: ReturnType<typeof useRmark>;
}>();

const root = ref<HTMLDivElement | null>(null);
const ready = ref(false);
const codeRect = ref<{ x: number; y: number; text: string } | null>(null);

onMounted(async () => {
  if (!root.value) {
    return;
  }
  await props.instance.init(root.value);
  ready.value = true;
  // DEV/`?dev=1` hook the smoke script uses to await readiness.
  const w = window as unknown as { __rmark?: unknown };
  if (import.meta.env.DEV || new URLSearchParams(location.search).get('dev') === '1') {
    w.__rmark = props.instance.instance.value;
  }
  attachPointerTracking();
});

function attachPointerTracking(): void {
  const el = root.value;
  if (!el) {
    return;
  }
  el.addEventListener('pointermove', (e: PointerEvent) => {
    const inst = props.instance.instance.value;
    if (!inst) {
      return;
    }
    const rect = el.getBoundingClientRect();
    const hit = inst.hitTest(e.clientX - rect.left, e.clientY - rect.top);
    if (hit) {
      const source = inst.codeBlockSourceAt(hit.offset);
      const blockRect = source !== null ? inst.rectOf(hit.offset) : null;
      if (source !== null && blockRect) {
        // Just above the block's top-right; 8px lift, 16px inset. Both
        // blockRect.y and the button live in the host's local space.
        codeRect.value = {
          x: rect.width - 16,
          y: blockRect.y - 8,
          text: source,
        };
        return;
      }
    }
    codeRect.value = null;
  });
  el.addEventListener('pointerleave', () => {
    codeRect.value = null;
  });
}

watch(
  () => props.instance.error.value,
  (msg) => {
    if (msg) {
      console.error('[rmark-web-app]', msg);
    }
  },
);
</script>

<template>
  <div ref="root" class="view-root">
    <div v-if="instance.error.value" class="view-error">
      <p>Failed to initialize the viewer:</p>
      <pre>{{ instance.error.value }}</pre>
    </div>
    <div v-else-if="!ready" class="view-loading">Loading…</div>
    <CopyCodeButton v-if="codeRect" :y="codeRect.y" :text="codeRect.text" @copied="codeRect = null" />
  </div>
</template>

<style scoped>
.view-root {
  position: relative;
  flex: 1;
  min-width: 0;
  min-height: 0;
  overflow: hidden;
}

.view-loading,
.view-error {
  position: absolute;
  inset: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  color: var(--fg-muted);
  pointer-events: none;
}

.view-error pre {
  max-width: 80%;
  white-space: pre-wrap;
  color: var(--danger);
}
</style>

<script setup lang="ts">
// The floating copy-code affordance (host-side, positioned from
// hitTest/rectOf in MarkdownView).
import { ref } from 'vue';

const props = defineProps<{ y: number; text: string }>();
const emit = defineEmits<{ copied: [] }>();
const copied = ref(false);

async function copy(): Promise<void> {
  try {
    await navigator.clipboard.writeText(props.text);
    copied.value = true;
    setTimeout(() => {
      copied.value = false;
      emit('copied');
    }, 800);
  } catch {
    // clipboard denied — leave the button; nothing else to do here.
  }
}
</script>

<template>
  <button class="copy-code" :style="{ top: `${y}px` }" @click="copy">
    {{ copied ? 'Copied!' : 'Copy' }}
  </button>
</template>

<style scoped>
.copy-code {
  position: absolute;
  right: 16px;
  z-index: 5;
  padding: 2px 10px;
  font-size: 12px;
  border-radius: 6px;
  border: 1px solid var(--border);
  background: var(--bg-chrome);
  color: var(--fg);
  cursor: pointer;
}

.copy-code:hover {
  border-color: var(--accent);
}
</style>

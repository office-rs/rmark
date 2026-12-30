/// <reference types="vite/client" />

declare module '*.vue' {
  import type { DefineComponent } from 'vue';
  const component: DefineComponent<Record<string, never>, Record<string, never>, unknown>;
  export default component;
}

declare module 'virtual:rword-fonts' {
  /** The served/emitted merged manifest URL (vite plugin channel). */
  export const manifestUrl: string;
}

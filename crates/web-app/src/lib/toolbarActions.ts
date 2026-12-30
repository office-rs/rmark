// Toolbar action descriptors + the two pure mappings the Toolbar renders
// from (Plan E task 10): `applyTransform` proxies a button id to the
// RmarkEditor transform method, `isActionActive` maps FormatState → the
// pressed state. Kept framework-free so vitest can pin them without
// mounting components (the suite has no component-testing precedent).
// Icon labels are plain text — the plan leaves icon sourcing open.

import type { FormatState, RmarkEditor } from '@office-rs/rmark';

/** One toolbar button: a stable id, display text, and its transform. */
export interface ToolbarAction {
  /** Button id; doubles as the `isActionActive` key. */
  id: string;
  /** Text label (minimal-glyph approach — no icon assets). */
  label: string;
  /** Tooltip / aria-label. */
  title: string;
  /** The transform name (the `useRmark.transform()` proxy key). */
  method: string;
  /** Fixed arguments (e.g. heading level, table size). */
  args?: Record<string, unknown>;
}

/** The inline / block formatting groups (shared with the other hosts). */
export const TOOLBAR_ACTIONS: ToolbarAction[] = [
  { id: 'bold', label: 'B', title: '粗体', method: 'bold' },
  { id: 'italic', label: 'I', title: '斜体', method: 'italic' },
  { id: 'strike', label: 'S', title: '删除线', method: 'strike' },
  { id: 'code', label: '</>', title: '行内代码', method: 'code' },
  // link/image take their url from a host prompt and carry args there;
  // the entries below only describe the button.
  { id: 'link', label: '链接', title: '链接（输入 URL）', method: 'link' },
  { id: 'h1', label: 'H1', title: '一级标题', method: 'heading', args: { level: 1 } },
  { id: 'h2', label: 'H2', title: '二级标题', method: 'heading', args: { level: 2 } },
  { id: 'h3', label: 'H3', title: '三级标题', method: 'heading', args: { level: 3 } },
  { id: 'bulletList', label: '• 列表', title: '无序列表', method: 'bulletList' },
  { id: 'orderedList', label: '1. 列表', title: '有序列表', method: 'orderedList' },
  { id: 'taskList', label: '☑ 任务', title: '任务列表', method: 'taskList' },
  { id: 'quote', label: '引用', title: '引用块', method: 'blockquote' },
  { id: 'codeBlock', label: '代码块', title: '围栏代码块', method: 'codeBlock' },
  { id: 'hr', label: '— 分隔线', title: '水平分隔线', method: 'horizontalRule' },
  { id: 'image', label: '图片', title: '图片（输入 URL）', method: 'image' },
  { id: 'table', label: '表格', title: '插入 2×2 表格', method: 'insertTable', args: { rows: 2, cols: 2 } },
];

/** The in-table operations (enabled while the caret sits in a table). */
export const TABLE_ACTIONS: ToolbarAction[] = [
  { id: 'insertTableRow', label: '加行', title: '表格加行', method: 'insertTableRow' },
  { id: 'insertTableColumn', label: '加列', title: '表格加列', method: 'insertTableColumn' },
  { id: 'deleteTableRow', label: '删行', title: '表格删行', method: 'deleteTableRow' },
  { id: 'deleteTableColumn', label: '删列', title: '表格删列', method: 'deleteTableColumn' },
];

/** TOOLBAR_ACTIONS split into the visual button groups (dividers between). */
export const TOOLBAR_GROUPS: ToolbarAction[][] = [
  TOOLBAR_ACTIONS.slice(0, 5), // B / I / S / code / link
  TOOLBAR_ACTIONS.slice(5, 8), // H1 H2 H3
  TOOLBAR_ACTIONS.slice(8, 11), // ul / ol / task
  TOOLBAR_ACTIONS.slice(11, 13), // quote / code block
  TOOLBAR_ACTIONS.slice(13), // hr / image / table
];

/**
 * Dispatch one transform against the editor by name. `args` carries the
 * per-call parameters (link/image url, heading level override, table
 * size); unknown names return false without touching the instance.
 */
export function applyTransform(
  inst: RmarkEditor,
  method: string,
  args?: Record<string, unknown>,
): boolean {
  switch (method) {
    case 'bold':
      return inst.bold();
    case 'italic':
      return inst.italic();
    case 'strike':
      return inst.strike();
    case 'code':
      return inst.code();
    case 'link':
      return inst.link(requiredString(args, 'url'));
    case 'heading': {
      const level = args?.['level'];
      return inst.heading(typeof level === 'number' ? level : null);
    }
    case 'bulletList':
      return inst.bulletList();
    case 'orderedList':
      return inst.orderedList();
    case 'taskList':
      return inst.taskList();
    case 'blockquote':
      return inst.blockquote();
    case 'codeBlock':
      return inst.codeBlock(optionalString(args, 'lang'));
    case 'horizontalRule':
      return inst.horizontalRule();
    case 'image':
      return inst.image(requiredString(args, 'url'), optionalString(args, 'alt'));
    case 'insertTable':
      return inst.insertTable(Number(args?.['rows'] ?? 2), Number(args?.['cols'] ?? 2));
    case 'insertTableRow':
      return inst.insertTableRow();
    case 'insertTableColumn':
      return inst.insertTableColumn();
    case 'deleteTableRow':
      return inst.deleteTableRow();
    case 'deleteTableColumn':
      return inst.deleteTableColumn();
    case 'indent':
      return inst.indent();
    case 'outdent':
      return inst.outdent();
    default:
      return false;
  }
}

/**
 * FormatState → the pressed state of one button. Insert-only actions
 * (hr / image / table / table ops) have no active state and stay false.
 */
export function isActionActive(state: FormatState, id: string): boolean {
  switch (id) {
    case 'bold':
      return state.bold;
    case 'italic':
      return state.italic;
    case 'strike':
      return state.strike;
    case 'code':
      return state.code;
    case 'link':
      return state.link !== null;
    case 'h1':
      return state.heading === 1;
    case 'h2':
      return state.heading === 2;
    case 'h3':
      return state.heading === 3;
    case 'bulletList':
      return state.list === 'bullet';
    case 'orderedList':
      return state.list === 'ordered';
    case 'taskList':
      return state.list === 'task';
    case 'quote':
      return state.quote;
    case 'codeBlock':
      return state.codeBlock;
    default:
      return false;
  }
}

function requiredString(args: Record<string, unknown> | undefined, key: string): string {
  const value = args?.[key];
  return typeof value === 'string' ? value : '';
}

function optionalString(
  args: Record<string, unknown> | undefined,
  key: string,
): string | undefined {
  const value = args?.[key];
  return typeof value === 'string' && value.length > 0 ? value : undefined;
}

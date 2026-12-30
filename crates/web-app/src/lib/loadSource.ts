// Initial-load resolution and file-drop filtering (pure; vitest-covered).

export type LoadRequest =
  | { kind: 'url'; url: string }
  | { kind: 'text'; name: string; text: string }
  | { kind: 'sample' };

/** `?url=` wins (a pasted absolute .md url); everything else → the sample. */
export function resolveInitialLoad(search: string): LoadRequest {
  const url = new URLSearchParams(search).get('url');
  if (url) {
    return { kind: 'url', url };
  }
  return { kind: 'sample' };
}

/** Fetch one request to `{name, text}`; a non-ok response names the status. */
export async function loadRequestToText(
  req: LoadRequest,
  fetchImpl: typeof fetch = fetch,
): Promise<{ name: string; text: string }> {
  if (req.kind === 'text') {
    return { name: req.name, text: req.text };
  }
  const url = req.kind === 'url' ? req.url : `${import.meta.env.BASE_URL}sample.md`;
  const res = await fetchImpl(url);
  if (!res.ok) {
    throw new Error(`failed to load ${url}: HTTP ${res.status}`);
  }
  const text = await res.text();
  return { name: req.kind === 'url' ? url.split('/').pop() || url : 'sample.md', text };
}

/** The first dropped .md/.markdown file, or null. */
export function droppedMarkdown(files: File[]): File | null {
  for (const file of files) {
    const name = file.name.toLowerCase();
    if (name.endsWith('.md') || name.endsWith('.markdown')) {
      return file;
    }
  }
  return null;
}

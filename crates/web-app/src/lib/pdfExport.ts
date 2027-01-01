// The PDF export download helpers (Plan G task 6; pure / DOM-thin so
// vitest covers both without the SDK or wasm).

/**
 * The PDF's name stem: the open file's stem, else "document" (the same
 * default title the native hosts use). `notes.md` → `notes`,
 * `a.b.md` → `a.b`, extensionless → itself.
 */
export function pdfStem(name: string | undefined): string {
  const stem = name?.replace(/\.[^.]+$/, '') ?? '';
  return stem || 'document';
}

/**
 * Download the PDF bytes as `<stem>.pdf`: Blob → object URL → anchor
 * click → revoke (the SDK's `writeMarkdown` download path, with the
 * `application/pdf` type).
 */
export function downloadPdfBytes(bytes: Uint8Array, stem: string): void {
  const url = URL.createObjectURL(new Blob([bytes], { type: 'application/pdf' }));
  const anchor = document.createElement('a');
  anchor.href = url;
  anchor.download = `${stem}.pdf`;
  anchor.click();
  URL.revokeObjectURL(url);
}

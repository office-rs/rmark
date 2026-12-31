// The autosave post-write finish decision (pure; vitest-covered).

/** What the debounced autosave does after its write resolves. */
export type AutosaveOutcome = 'finish' | 'rearm' | 'skip';

/**
 * Decide the post-write bookkeeping (Plan F task 7, fix round 2). The
 * discriminator for a concurrent edit is CONTENT DRIFT — the source at
 * write-start vs. the live source after the write — never the kernel's
 * dirty flag: dirty is the write's precondition and only markSaved
 * clears it, so it is true on every clean write (the vacuous re-check
 * that made autosave never finish).
 *
 * - `'skip'` — the session switched mid-write (`recordLoaded` /
 *   `saveFileAs` replaced the file record): the new document owns the
 *   state; the old write closes nothing.
 * - `'rearm'` — the document drifted from the written bytes (edits
 *   landed during the async write): the disk holds stale bytes, keep
 *   dirty and debounce again for the follow-up write.
 * - `'finish'` — the written bytes are still current: close the save
 *   point (kernel markSaved → dirty false → 已保存 clock).
 */
export function decideAutosaveFinish(
  sessionChanged: boolean,
  textChanged: boolean,
): AutosaveOutcome {
  if (sessionChanged) {
    return 'skip';
  }
  return textChanged ? 'rearm' : 'finish';
}

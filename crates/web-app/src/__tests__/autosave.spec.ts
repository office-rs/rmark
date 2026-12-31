import { describe, expect, it } from 'vitest';
import { decideAutosaveFinish } from '../lib/autosave';

describe('decideAutosaveFinish', () => {
  it('a normal write (no concurrent edit) finishes the save point', () => {
    // This is the case the old post-write isDirty() re-check got wrong:
    // dirty is the write's precondition and only markSaved clears it, so
    // it was true on every clean write and finishSave never ran.
    expect(decideAutosaveFinish(false, false)).toBe('finish');
  });

  it('a real mid-write edit re-arms and keeps the document dirty', () => {
    // The disk now holds older bytes than the document: stay dirty,
    // debounce again for the follow-up write.
    expect(decideAutosaveFinish(false, true)).toBe('rearm');
  });

  it('a cancelled/switched session skips cleanly', () => {
    // The open/save-as flow replaced the file record mid-write: the new
    // document owns the state, the old write must not close anything.
    expect(decideAutosaveFinish(true, false)).toBe('skip');
    expect(decideAutosaveFinish(true, true)).toBe('skip');
  });
});

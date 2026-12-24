import { get } from 'svelte/store';
import { _ } from 'svelte-i18n';
import { ApiError } from '@metocast/core-client';

/** Why the core refused a change to a recording's video, in the operator's words. */
export function refusal(error: unknown): string {
  if (!(error instanceof ApiError) || error.code === null) return String(error);
  const key = `video.errors.${error.code}`;
  const text = get(_)(key);
  // Anything else is YouTube's own explanation, passed on by the core.
  return text === key ? error.code : text;
}

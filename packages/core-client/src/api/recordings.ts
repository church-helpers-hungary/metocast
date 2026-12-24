import { z } from 'zod';
import { apiFetch } from './client.js';
import {
  RecordingSchema,
  RecordingWithEventSchema,
  SubtitlesResultSchema,
  type Recording,
  type RecordingWithEvent,
  type CreateRecordingPayload,
  type FlagUploadItem,
  type SubtitlesResult,
  type UpdateRecordingPayload,
} from '../schemas/recording.js';

export function deleteRecording(
  eventId: string,
  recordingId: string,
  deleteFile = false,
): Promise<void> {
  const qs = deleteFile ? '?delete_file=true' : '';
  return apiFetch(`/api/events/${eventId}/recordings/${recordingId}${qs}`, z.void(), {
    method: 'DELETE',
  });
}

export function listRecordings(eventId: string): Promise<Recording[]> {
  return apiFetch(`/api/events/${eventId}/recordings`, z.array(RecordingSchema));
}

export function createRecording(
  eventId: string,
  payload: CreateRecordingPayload,
): Promise<Recording> {
  return apiFetch(`/api/events/${eventId}/recordings`, RecordingSchema, {
    method: 'POST',
    body: payload,
  });
}

export function flagRecordingsForUpload(eventId: string, items: FlagUploadItem[]): Promise<void> {
  return apiFetch(`/api/events/${eventId}/recordings/flag-upload`, z.void(), {
    method: 'POST',
    body: { recordings: items },
  });
}

export function listAllRecordings(
  filter?: 'not_flagged' | 'flagged' | 'in_progress' | 'uploaded',
): Promise<RecordingWithEvent[]> {
  const qs = filter ? `?filter=${filter}` : '';
  return apiFetch(`/api/recordings${qs}`, z.array(RecordingWithEventSchema));
}

/** Stores what the recording's YouTube video should say; `updateYoutubeVideo` sends it. */
export function updateRecording(id: string, payload: UpdateRecordingPayload): Promise<Recording> {
  return apiFetch(`/api/recordings/${id}`, RecordingSchema, { method: 'PUT', body: payload });
}

/** Sends the stored title, description and language to the video already on YouTube. */
export function updateYoutubeVideo(id: string): Promise<{ videoId: string }> {
  return apiFetch(`/api/recordings/${id}/youtube`, z.object({ videoId: z.string() }), {
    method: 'POST',
  });
}

/** Gives the recording an `.srt` or `.vtt` file's text as its captions in `language`. */
export function addRecordingSubtitles(
  id: string,
  language: string,
  text: string,
  offsetSeconds = 0,
): Promise<SubtitlesResult> {
  return apiFetch(`/api/recordings/${id}/subtitles`, SubtitlesResultSchema, {
    method: 'POST',
    body: { language, text, offset_seconds: offsetSeconds },
  });
}

/** English captions from the live transcript; without a delay the OpenAI connector's lag is used. */
export function subtitlesFromTranscript(
  id: string,
  delaySeconds?: number,
): Promise<SubtitlesResult> {
  return apiFetch(`/api/recordings/${id}/subtitles/from-transcript`, SubtitlesResultSchema, {
    method: 'POST',
    body: delaySeconds === undefined ? {} : { delay_seconds: delaySeconds },
  });
}

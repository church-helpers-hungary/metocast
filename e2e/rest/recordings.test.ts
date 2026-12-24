/**
 * E2E tests for Recordings REST API.
 * Requires the server running at localhost:3737 with TAURI_TEST_TOKEN set.
 */

import { describe, it, expect, beforeAll, afterAll } from 'vitest';
import { apiClient } from '../helpers/client.js';

interface Recording {
  id: string;
  eventId: string;
  filePath: string;
  fileName: string;
  fileSize: number;
  durationSeconds: number;
  detectedAt: string;
  whitelisted: boolean;
  uploaded: boolean;
  uploads: string[];
  createdAt: string;
  updatedAt: string;
}

interface Event {
  id: string;
  title: string;
}

const MISSING = '00000000-0000-0000-0000-000000000000';
const isLive = !!process.env.TAURI_TEST_TOKEN;

describe.skipIf(!isLive)('Recordings REST API', () => {
  let eventId: string;
  let recordingId: string;

  beforeAll(async () => {
    const res = await apiClient.post<Event>('/api/events', {
      title: 'E2E Recordings Test Event',
      date_time: new Date(Date.now() + 86400000).toISOString(),
      speaker: 'Test',
      description: '',
    });
    expect(res.status).toBe(201);
    eventId = res.body.id;
  });

  afterAll(async () => {
    if (eventId) {
      await apiClient.delete(`/api/events/${eventId}`);
    }
  });

  it('GET /api/events/:id/recordings → 200 with array', async () => {
    const res = await apiClient.get<Recording[]>(`/api/events/${eventId}/recordings`);
    expect(res.status).toBe(200);
    expect(Array.isArray(res.body)).toBe(true);
  });

  it('POST /api/events/:id/recordings → 201', async () => {
    const res = await apiClient.post<Recording>(`/api/events/${eventId}/recordings`, {
      file_path: '/tmp/e2e-test.mp4',
      file_name: 'e2e-test.mp4',
      file_size: 1024,
      duration_seconds: 60.0,
    });
    expect(res.status).toBe(201);
    expect(res.body).toHaveProperty('id');
    recordingId = res.body.id;
  });

  it('PUT /api/recordings/:id → edits only what it names', async () => {
    const path = `/api/recordings/${recordingId}`;
    const edited = await apiClient.put<Record<string, unknown>>(path, {
      custom_description: '00:00 Kezdés',
      custom_title_en: 'Fourth Sunday of Advent',
    });
    expect(edited.status).toBe(200);
    expect(edited.body).toMatchObject({
      customDescription: '00:00 Kezdés',
      customTitleEn: 'Fourth Sunday of Advent',
      language: 'hu',
    });
    const cleared = await apiClient.put<Record<string, unknown>>(path, { custom_title_en: ' ' });
    expect(cleared.body).toMatchObject({ customDescription: '00:00 Kezdés', customTitleEn: null });
    expect((await apiClient.put(path, { language: 'Magyar' })).status).toBe(400);
    expect((await apiClient.put(`/api/recordings/${MISSING}`, {})).status).toBe(404);
  });

  it('POST /api/recordings/:id/youtube → 409 before it is uploaded', async () => {
    const res = await apiClient.post<{ error: string }>(`/api/recordings/${recordingId}/youtube`);
    expect(res.status).toBe(409);
    expect(res.body.error).toBe('not_uploaded');
  });

  it('POST /api/recordings/:id/subtitles → moved, clipped and kept for the upload', async () => {
    const text =
      '1\n00:00:01,000 --> 00:00:03,000\nGrace to you.\n\n' +
      '2\n00:02:00,000 --> 00:02:03,000\nAfter the end.\n';
    const path = `/api/recordings/${recordingId}/subtitles`;
    const res = await apiClient.post<unknown>(path, { language: 'en', text, offset_seconds: 2 });
    expect(res.status).toBe(200);
    expect(res.body).toEqual({ language: 'en', captions: 1, sentToYoutube: false });
    const vtt = await apiClient.get<string>(`/api/recordings/${recordingId}/captions.vtt`);
    expect(vtt.status).toBe(200);
    expect(JSON.stringify(vtt.body)).toContain('00:00:03.000 --> 00:00:05.000');
    expect((await apiClient.post(path, { language: 'en', text: 'no captions' })).status).toBe(400);
    expect((await apiClient.post(path, { language: 'English', text })).status).toBe(400);
  });

  it('POST …/subtitles/from-transcript → 409 for a file added by hand', async () => {
    const res = await apiClient.post<{ error: string }>(
      `/api/recordings/${recordingId}/subtitles/from-transcript`,
      {},
    );
    expect(res.status).toBe(409);
    expect(res.body.error).toBe('recording_start_unknown');
  });

  it('GET /api/recordings → 200 with array (all recordings)', async () => {
    const res = await apiClient.get<Recording[]>('/api/recordings');
    expect(res.status).toBe(200);
    expect(Array.isArray(res.body)).toBe(true);
  });

  it('GET /api/recordings/untracked → 200 with array', async () => {
    const res = await apiClient.get<Recording[]>('/api/recordings/untracked');
    expect(res.status).toBe(200);
    expect(Array.isArray(res.body)).toBe(true);
  });

  it('DELETE /api/events/:id/recordings/:recordingId → 204', async () => {
    expect(recordingId).toBeDefined();
    const res = await apiClient.delete(`/api/events/${eventId}/recordings/${recordingId}`);
    expect(res.status).toBe(204);
  });
});

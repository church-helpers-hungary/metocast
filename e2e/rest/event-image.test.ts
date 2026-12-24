/**
 * E2E tests for the event image (`/api/events/{id}/image`, `/api/events/image`), its settings and
 * the logo for light backgrounds. Requires the isolated test server with TAURI_TEST_TOKEN set.
 */

import { describe, it, expect, afterAll } from 'vitest';
import { apiClient } from '../helpers/client.js';

const isLive = !!process.env.TAURI_TEST_TOKEN;
const BASE = process.env.TAURI_TEST_BASE_URL ?? 'http://localhost:3738';
const auth = { Authorization: `Bearer ${process.env.TAURI_TEST_TOKEN ?? ''}` };

interface StoredEvent {
  id: string;
  imageStyle: string;
  youtubeImageEnabled: boolean;
}

const draft = {
  title: 'Az élet kenyere',
  speaker: 'Minta Péter',
  dateTime: '2027-07-11T08:00:00Z',
  textus: 'János 6,35–51',
  leckio: '2Mózes 16,1–15',
};

const draw = (body: object, query = '') =>
  fetch(`${BASE}/api/events/image${query}`, {
    method: 'POST',
    headers: { ...auth, 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });

/** Width and height from a JPEG's start-of-frame segment. */
function jpegSize(bytes: Buffer): [number, number] {
  for (let at = 2; at < bytes.length; at += 2 + bytes.readUInt16BE(at + 2)) {
    const marker = bytes.readUInt8(at + 1);
    if (marker >= 0xc0 && marker <= 0xc2) {
      return [bytes.readUInt16BE(at + 7), bytes.readUInt16BE(at + 5)];
    }
  }
  throw new Error('not a JPEG');
}

const logo = (letters: string) =>
  `<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="${letters}"/></svg>`;

describe.skipIf(!isLive)('Event image REST API', () => {
  let eventId = '';

  afterAll(async () => {
    if (eventId) await apiClient.delete(`/api/events/${eventId}`);
    await apiClient.put('/api/settings/event-image', { sendToYoutube: true, style: 'default' });
    await fetch(`${BASE}/api/presenter/welcome/logo-on-light`, { method: 'DELETE', headers: auth });
  });

  it('draws a draft as a YouTube-sized JPEG, each style its own picture', async () => {
    const pictures = new Set<string>();
    for (const style of ['panel-dark', 'panel-light', 'plain-light', 'plain-dark']) {
      const res = await draw({ ...draft, style });
      expect(res.status).toBe(200);
      expect(res.headers.get('content-type')).toBe('image/jpeg');
      const bytes = Buffer.from(await res.arrayBuffer());
      expect(jpegSize(bytes)).toEqual([1280, 720]);
      expect(bytes.length).toBeLessThan(2 * 1024 * 1024);
      pictures.add(bytes.toString('base64'));
    }
    expect(pictures.size).toBe(4);
  });

  it('draws it as SVG with no text left to lay out, and at 8K', async () => {
    const svg = await draw(draft, '?format=svg');
    expect(svg.headers.get('content-type')).toBe('image/svg+xml');
    const text = await svg.text();
    expect(text).toContain('<path');
    expect(text).not.toContain('<text');

    const large = await draw({ ...draft, style: 'plain' }, '?width=7680');
    expect(large.status).toBe(200);
    expect(jpegSize(Buffer.from(await large.arrayBuffer()))).toEqual([7680, 4320]);
  }, 60_000);

  it('refuses an unknown style, a size above 8K and endless text', async () => {
    expect((await draw({ ...draft, style: 'neon' })).status).toBe(422);
    expect((await draw(draft, '?width=8000')).status).toBe(400);
    expect((await draw({ ...draft, title: 'a'.repeat(501) })).status).toBe(400);
  });

  it("keeps an event's style and YouTube choice when an update leaves them out", async () => {
    const base = { title: draft.title, date_time: draft.dateTime, speaker: draft.speaker };
    const created = await apiClient.post<StoredEvent>('/api/events', base);
    eventId = created.body.id;
    expect(created.body).toMatchObject({ imageStyle: 'default', youtubeImageEnabled: true });

    const url = `/api/events/${eventId}`;
    await apiClient.put(url, { ...base, image_style: 'plain-dark', youtube_image_enabled: false });
    const kept = await apiClient.put<StoredEvent>(url, base);
    expect(kept.body).toMatchObject({ imageStyle: 'plain-dark', youtubeImageEnabled: false });

    const image = await fetch(`${BASE}${url}/image`, { headers: auth });
    expect(image.headers.get('content-type')).toBe('image/jpeg');
    const same = await draw({ ...draft, textus: '', leckio: '', style: 'plain-dark' });
    expect(Buffer.from(await image.arrayBuffer())).toEqual(Buffer.from(await same.arrayBuffer()));
  });

  it('draws events without a style of their own in the one from the settings', async () => {
    const saved = await apiClient.put('/api/settings/event-image', {
      sendToYoutube: false,
      style: 'plain-light',
    });
    expect(saved.body).toEqual({ sendToYoutube: false, style: 'plain-light' });
    const standard = Buffer.from(await (await draw(draft)).arrayBuffer());
    const plain = Buffer.from(await (await draw({ ...draft, style: 'plain-light' })).arrayBuffer());
    expect(standard).toEqual(plain);
  });

  it('serves the logo for light backgrounds, which the OBS caption bar reads without a token', async () => {
    const builtIn = await (await fetch(`${BASE}/caption/logo`)).text();
    expect(builtIn).toContain('fill:#16181d');
    const put = await fetch(`${BASE}/api/presenter/welcome/logo-on-light`, {
      method: 'PUT',
      headers: { ...auth, 'Content-Type': 'application/octet-stream' },
      body: logo('#123456'),
    });
    expect(put.status).toBe(204);
    expect(await (await fetch(`${BASE}/caption/logo`)).text()).toContain('#123456');
    // A light image is drawn with it, a dark one is not.
    const svg = async (style: string) => (await draw({ ...draft, style }, '?format=svg')).text();
    const encoded = Buffer.from(logo('#123456')).toString('base64');
    expect(await svg('panel-light')).toContain(encoded);
    expect(await svg('panel-dark')).not.toContain(encoded);
  });

  it('shows old full-screen caption links the bar', async () => {
    const html = await (await fetch(`${BASE}/caption?type=preview&title=X&bold=Hit`)).text();
    expect(html).toContain('height: 150px');
    expect(html).toContain('Hit');
  });
});

/**
 * E2E tests for Presenter WebSocket commands.
 */

import { describe, it, expect, beforeAll, afterAll } from 'vitest';
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { apiClient } from '../helpers/client.js';
import { WsTestClient } from '../helpers/ws-client.js';

const isLive = !!process.env.TAURI_TEST_TOKEN;

describe.skipIf(!isLive)('Presenter WebSocket Commands', () => {
  let ws: WsTestClient;

  beforeAll(async () => {
    ws = new WsTestClient();
    await ws.waitForConnect();
  });

  afterAll(() => {
    ws.close();
  });

  it('presenter.status → presenter.state response', async () => {
    const msg = await ws.command({ type: 'presenter.status' }, 'presenter.state');
    expect(msg['type']).toBe('presenter.state');
    expect(msg['state']).toHaveProperty('loaded');
    expect(msg['state']).toHaveProperty('currentSlide');
    expect(msg['state']).toHaveProperty('totalSlides');
    expect(msg['state']).toHaveProperty('renderMode');
    expect(Array.isArray((msg['state'] as { svgSlides: unknown[] }).svgSlides)).toBe(true);
    expect(Array.isArray((msg['state'] as { slides: unknown[] }).slides)).toBe(true);
    expect(msg['svgOmitted']).toBe(false);
  });

  it('a presenter=frames client gets the state without SVGs unless it asks for them', async () => {
    const frames = new WsTestClient('presenter=frames');
    try {
      await frames.waitForConnect();
      // The state pushed on connect, light too; consumed so the replies below line up.
      const pushed = await frames.waitForMessage('presenter.state');
      expect(pushed['svgOmitted']).toBe(true);
      const light = await frames.command({ type: 'presenter.status' }, 'presenter.state');
      expect(light['svgOmitted']).toBe(true);
      const svgSlides = (light['state'] as { svgSlides: { svg: string }[] }).svgSlides;
      expect(svgSlides.every((slide) => slide.svg === '')).toBe(true);

      const full = await frames.command({ type: 'presenter.status', svg: true }, 'presenter.state');
      expect(full['svgOmitted']).toBe(false);
    } finally {
      frames.close();
    }
  });

  it('presentation.set_presenter_theme updates the shared presenter design', async () => {
    // Consume the settings snapshot pushed automatically when this client connected.
    await ws.waitForMessage('presentation.settings');

    const editorial = await ws.command(
      { type: 'presentation.set_presenter_theme', theme: 'editorial' },
      'presentation.settings',
    );
    expect(editorial['presenterTheme']).toBe('editorial');

    const restored = await ws.command(
      { type: 'presentation.set_presenter_theme', theme: 'classic' },
      'presentation.settings',
    );
    expect(restored['presenterTheme']).toBe('classic');
  });

  it('presenter.load with non-existent file → error response', async () => {
    const msg = await ws.command(
      { type: 'presenter.load', file_path: '/tmp/e2e-nonexistent.pptx' },
      'error',
    );
    expect(msg['type']).toBe('error');
    expect(typeof msg['message']).toBe('string');
  });

  it('events.presenter_list → backend-selected presenter event list', async () => {
    const msg = await ws.command({ type: 'events.presenter_list' }, 'events.presenter_list');
    expect(msg['type']).toBe('events.presenter_list');
    expect(Array.isArray(msg['events'])).toBe(true);
    expect(Object.prototype.hasOwnProperty.call(msg, 'selectedEventId')).toBe(true);
  });

  it('presenter.next on unloaded state → no crash (no-op)', async () => {
    // First ensure unloaded state
    await ws.command({ type: 'presenter.unload' }, 'presenter.state');
    // next on an empty presenter should silently no-op; request status to verify
    ws.send({ type: 'presenter.next' });
    const msg = await ws.command({ type: 'presenter.status' }, 'presenter.state');
    expect((msg['state'] as { loaded: boolean }).loaded).toBe(false);
  });
});

// Turning the web presenter on stops the slideshow in this Mac's own Keynote, so on a Mac this runs
// only with a stand-in `osascript` first in PATH, which E2E_OSASCRIPT_STUBBED=1 vouches for.
const drivesKeynote = process.platform === 'darwin' && process.env.E2E_OSASCRIPT_STUBBED !== '1';

describe.skipIf(!isLive || drivesKeynote)('Order of Service start slide', () => {
  let ws: WsTestClient;
  let folder = '';
  let eventId = '';

  beforeAll(async () => {
    ws = new WsTestClient();
    await ws.waitForConnect();
    folder = mkdtempSync(join(tmpdir(), 'metocast-start-slide-'));
  });

  afterAll(async () => {
    ws.send({ type: 'presenter.unload' });
    await apiClient.put('/api/settings/song-slide-folder', { path: '' });
    if (eventId) await apiClient.delete(`/api/events/${eventId}`);
    rmSync(folder, { recursive: true, force: true });
    ws.close();
  });

  it('opens a song at the slide its step names, not counting the blank closing slide', async () => {
    // The settings and slides sent on connect come before `order.state`: let them all arrive, so
    // none is taken for a reply below.
    await ws.waitForMessage('order.state');
    ws.discard();
    const settings = await ws.command(
      { type: 'presentation.set_use_web_presenter', enabled: true },
      'presentation.settings',
    );
    expect(settings['useWebPresenter']).toBe(true);
    await apiClient.put('/api/settings/song-slide-folder', { path: folder });
    const deck = await apiClient.post<{ filePath: string; slideCount: number }>('/api/ppt/song', {
      title: 'Záróének',
      lyrics: 'Első vers\n\nMásodik vers\n\nUtolsó vers',
    });
    // The title, three verses and the blank closing slide.
    expect(deck.body.slideCount).toBe(5);

    const event = await apiClient.post<{ id: string }>('/api/events', {
      title: 'E2E start slide',
      date_time: new Date(Date.now() + 86400000).toISOString(),
    });
    eventId = event.body.id;
    const starts = [
      [null, 1],
      [3, 3],
      [-1, 4],
      [-2, 3],
      [99, 5],
    ] as const;
    const order = await apiClient.put<{ items: { id: string }[] }>(`/api/events/${eventId}/order`, {
      items: starts.map(([startSlide]) => ({
        kind: 'song',
        title: 'Záróének',
        deckPath: deck.body.filePath,
        startSlide,
      })),
    });
    expect(order.status).toBe(200);

    for (const [index, [start, slide]] of starts.entries()) {
      ws.discard();
      await ws.command(
        { type: 'order.go', event_id: eventId, item_id: order.body.items[index]?.id },
        'ok',
      );
      // The first state sent already has the slide, so the screen never flashes the first one.
      const shown = await ws.waitForMessage('presenter.state');
      expect((shown['state'] as { currentSlide: number }).currentSlide, `start ${start}`).toBe(
        slide,
      );
    }
  });
});

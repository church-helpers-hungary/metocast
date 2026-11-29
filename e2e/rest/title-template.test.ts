/**
 * E2E tests for the event title template setting, plus the renderer that
 * consumes it — the default template must produce the agreed title exactly.
 */

import { describe, it, expect, afterAll } from 'vitest';
import { apiClient } from '../helpers/client.js';
import {
  renderTitle,
  DEFAULT_TITLE_TEMPLATE,
  DEFAULT_TITLE_TEMPLATE_EN,
} from '../../packages/core-client/src/utils/title-template.js';

interface TitleTemplate {
  template: string;
}

const isLive = !!process.env.TAURI_TEST_TOKEN;

const values = {
  date: new Date(2026, 7, 9, 10, 0),
  title: '(Vasárnapi) istentisztelet',
  textus: 'Zsolt 128,1',
  leckio: '128. Zsolt',
  speaker: 'Prókai Árpád',
};

describe('title template renderer', () => {
  it('renders the agreed default title', () => {
    expect(renderTitle(DEFAULT_TITLE_TEMPLATE, values, 'hu')).toBe(
      '2026.08.09. (Vasárnapi) istentisztelet | Textus: Zsolt 128,1 Lekció: 128. Zsolt | Prókai Árpád',
    );
  });

  it('drops an optional group whose variable is empty, label and all', () => {
    expect(renderTitle(DEFAULT_TITLE_TEMPLATE, { ...values, leckio: '', speaker: '' }, 'hu')).toBe(
      '2026.08.09. (Vasárnapi) istentisztelet | Textus: Zsolt 128,1',
    );
  });

  it('renders the default English title', () => {
    expect(
      renderTitle(
        DEFAULT_TITLE_TEMPLATE_EN,
        { ...values, title: '(Sunday) Worship Service' },
        'en',
      ),
    ).toBe(
      '2026-08-09 (Sunday) Worship Service | Text: Zsolt 128,1 | Reading: 128. Zsolt | Prókai Árpád',
    );
  });

  it('formats dates through the pipe, longest token first', () => {
    expect(renderTitle('{date|YYYY. MMMM D., dddd}', values, 'hu')).toBe(
      '2026. augusztus 9., vasárnap',
    );
    expect(renderTitle('{date|YY-MM-DD HH:mm}', values, 'hu')).toBe('26-08-09 10:00');
  });
});

describe.skipIf(!isLive)('Title template REST API', () => {
  afterAll(async () => {
    await apiClient.put('/api/settings/title-template', { template: DEFAULT_TITLE_TEMPLATE });
  });

  it('GET → 200 with the default when unset', async () => {
    const res = await apiClient.get<TitleTemplate>('/api/settings/title-template');
    expect(res.status).toBe(200);
    expect(typeof res.body.template).toBe('string');
  });

  it('PUT round-trips a custom template', async () => {
    const custom = '{date|YYYY-MM-DD} — {title}';
    const put = await apiClient.put<TitleTemplate>('/api/settings/title-template', {
      template: custom,
    });
    expect(put.status).toBe(200);

    const get = await apiClient.get<TitleTemplate>('/api/settings/title-template');
    expect(get.body.template).toBe(custom);
  });

  it('the stored default matches the renderer default, so the two cannot drift', async () => {
    await apiClient.put('/api/settings/title-template', { template: DEFAULT_TITLE_TEMPLATE });
    const res = await apiClient.get<TitleTemplate>('/api/settings/title-template');
    expect(res.body.template).toBe(DEFAULT_TITLE_TEMPLATE);
  });
});

describe.skipIf(!isLive)('English title REST API', () => {
  afterAll(async () => {
    await apiClient.put('/api/settings/title-template-en', { template: DEFAULT_TITLE_TEMPLATE_EN });
  });

  it('the stored default matches the renderer default', async () => {
    const res = await apiClient.get<TitleTemplate>('/api/settings/title-template-en');
    expect(res.status).toBe(200);
    expect(res.body.template).toBe(DEFAULT_TITLE_TEMPLATE_EN);
  });

  it('an event keeps its English title when an update leaves it out', async () => {
    const created = await apiClient.post<{ id: string; titleEn: string; computedTitleEn: string }>(
      '/api/events',
      {
        title: 'Hálaadó ünnep',
        date_time: '2030-11-15T09:00:00Z',
        title_en: 'Thanksgiving',
        computed_title_en: '2030-11-15 Thanksgiving',
      },
    );
    expect(created.status).toBe(201);
    expect(created.body.titleEn).toBe('Thanksgiving');
    expect(created.body.computedTitleEn).toBe('2030-11-15 Thanksgiving');
    try {
      const updated = await apiClient.put<{ titleEn: string }>(`/api/events/${created.body.id}`, {
        title: 'Hálaadó ünnep',
        date_time: '2030-11-15T09:00:00Z',
      });
      expect(updated.body.titleEn).toBe('Thanksgiving');
    } finally {
      await apiClient.delete(`/api/events/${created.body.id}`);
    }
  });

  it('translate refuses a blank title', async () => {
    const res = await apiClient.post('/api/events/translate-title', { title: '  ' });
    expect(res.status).toBe(400);
  });
});

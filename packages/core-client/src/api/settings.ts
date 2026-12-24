import { apiFetch } from './client.js';
import {
  EventImageSettingsSchema,
  TitleTemplateSchema,
  SlideFolderSchema,
  type EventImageSettings,
  type TitleTemplate,
  type SlideFolder,
} from '../schemas/settings.js';

export function getTitleTemplate(): Promise<TitleTemplate> {
  return apiFetch('/api/settings/title-template', TitleTemplateSchema);
}

export function setTitleTemplate(template: string): Promise<TitleTemplate> {
  return apiFetch('/api/settings/title-template', TitleTemplateSchema, {
    method: 'PUT',
    body: { template },
  });
}

/** The template of the English line published as the YouTube `en` title. */
export function getTitleTemplateEn(): Promise<TitleTemplate> {
  return apiFetch('/api/settings/title-template-en', TitleTemplateSchema);
}

export function setTitleTemplateEn(template: string): Promise<TitleTemplate> {
  return apiFetch('/api/settings/title-template-en', TitleTemplateSchema, {
    method: 'PUT',
    body: { template },
  });
}

/** Where the core writes generated Bible slide decks. Empty means unconfigured. */
export function getSlideFolder(): Promise<SlideFolder> {
  return apiFetch('/api/settings/slide-folder', SlideFolderSchema);
}

/** Where the core writes generated song slide decks. Empty means unconfigured. */
export function getSongSlideFolder(): Promise<SlideFolder> {
  return apiFetch('/api/settings/song-slide-folder', SlideFolderSchema);
}

export function setSongSlideFolder(path: string): Promise<SlideFolder> {
  return apiFetch('/api/settings/song-slide-folder', SlideFolderSchema, {
    method: 'PUT',
    body: { path },
  });
}

export function setSlideFolder(path: string): Promise<SlideFolder> {
  return apiFetch('/api/settings/slide-folder', SlideFolderSchema, {
    method: 'PUT',
    body: { path },
  });
}

export function getEventImageSettings(): Promise<EventImageSettings> {
  return apiFetch('/api/settings/event-image', EventImageSettingsSchema);
}

export function setEventImageSettings(settings: EventImageSettings): Promise<EventImageSettings> {
  return apiFetch('/api/settings/event-image', EventImageSettingsSchema, {
    method: 'PUT',
    body: settings,
  });
}

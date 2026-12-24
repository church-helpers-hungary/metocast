import { loadHostStore } from '../host/index.js';

const browser = typeof window !== 'undefined';

export type Resolution = '1080p' | '4k';

export interface CaptionSettings {
  boldText: string;
  lightText: string;
  color: string;
  showLogo: boolean;
  logoAlt: string;
  resolution: Resolution;
}

/** The caption bar's size in OBS. */
export const CAPTION_DIMENSIONS: Record<Resolution, { width: number; height: number }> = {
  '1080p': { width: 1920, height: 150 },
  '4k': { width: 3840, height: 300 },
};

const STORE_NAME = 'caption-settings.json';

const DEFAULT_SETTINGS: CaptionSettings = {
  boldText: '',
  lightText: '',
  color: 'black',
  showLogo: true,
  logoAlt: '',
  resolution: '1080p',
};

function getDefaultSettings(): CaptionSettings {
  return { ...DEFAULT_SETTINGS };
}

async function getSettings(): Promise<CaptionSettings> {
  if (!browser) return getDefaultSettings();

  try {
    const store = await loadHostStore(STORE_NAME);
    if (store) {
      const [boldText, lightText, color, showLogo, logoAlt, resolution] = await Promise.all([
        store.get<string>('boldText'),
        store.get<string>('lightText'),
        store.get<string>('color'),
        store.get<boolean>('showLogo'),
        store.get<string>('logoAlt'),
        store.get<Resolution>('resolution'),
      ]);

      return {
        boldText: boldText ?? DEFAULT_SETTINGS.boldText,
        lightText: lightText ?? DEFAULT_SETTINGS.lightText,
        color: color ?? DEFAULT_SETTINGS.color,
        showLogo: showLogo ?? DEFAULT_SETTINGS.showLogo,
        logoAlt: logoAlt ?? DEFAULT_SETTINGS.logoAlt,
        resolution: resolution ?? DEFAULT_SETTINGS.resolution,
      };
    }
  } catch (error) {
    console.warn('Failed to load caption settings from Tauri store:', error);
  }

  // Browser localStorage fallback
  try {
    const raw = localStorage.getItem(STORE_NAME);
    if (raw) {
      return { ...DEFAULT_SETTINGS, ...(JSON.parse(raw) as Partial<CaptionSettings>) };
    }
  } catch {
    // ignore parse errors
  }
  return getDefaultSettings();
}

async function saveSettings(settings: Partial<CaptionSettings>): Promise<void> {
  if (!browser) return;

  const merged = { ...(await getSettings()), ...settings };

  try {
    const store = await loadHostStore(STORE_NAME);
    if (store) {
      const keys = Object.keys(merged) as Array<keyof CaptionSettings>;
      await Promise.all(keys.map((key) => store.set(key, merged[key])));
      await store.save();
      return;
    }
  } catch (error) {
    console.warn('Failed to save caption settings to Tauri store:', error);
  }

  // Browser localStorage fallback
  localStorage.setItem(STORE_NAME, JSON.stringify(merged));
}

export const captionSettingsStore = { getDefaultSettings, getSettings, saveSettings };

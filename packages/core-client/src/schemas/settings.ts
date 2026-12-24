import { z } from 'zod';
import { ImageStyleSchema } from './event.js';

export const TitleTemplateSchema = z.object({
  template: z.string(),
});

export type TitleTemplate = z.infer<typeof TitleTemplateSchema>;

/** How events' images look by default, and whether YouTube gets them as thumbnails. */
export const EventImageSettingsSchema = z.object({
  sendToYoutube: z.boolean(),
  style: ImageStyleSchema,
});

export type EventImageSettings = z.infer<typeof EventImageSettingsSchema>;

export const SlideFolderSchema = z.object({
  path: z.string(),
});

export type SlideFolder = z.infer<typeof SlideFolderSchema>;

export const PresentationFontsStatusSchema = z.object({
  supported: z.boolean(),
  installed: z.boolean(),
  installDir: z.string().nullable(),
});

export type PresentationFontsStatus = z.infer<typeof PresentationFontsStatusSchema>;

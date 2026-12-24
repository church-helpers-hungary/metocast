import { z } from 'zod';

export const RecordingUploadSchema = z.object({
  recordingId: z.string().uuid(),
  platform: z.string(),
  state: z.enum(['pending', 'uploading', 'paused', 'completed', 'failed']),
  progressBytes: z.number().int(),
  totalBytes: z.number().int(),
  visibility: z.string(),
  videoId: z.string().nullish(),
  videoUrl: z.string().nullish(),
  error: z.string().nullish(),
  startedAt: z.string().nullish(),
  completedAt: z.string().nullish(),
  updatedAt: z.string(),
});

export type RecordingUpload = z.infer<typeof RecordingUploadSchema>;

export const RecordingSchema = z.object({
  id: z.string().uuid(),
  eventId: z.string().uuid(),
  filePath: z.string(),
  fileName: z.string(),
  fileSize: z.number().int().nonnegative(),
  durationSeconds: z.number().nonnegative(),
  mediaKind: z.string(),
  source: z.string(),
  metadata: z.record(z.string(), z.unknown()),
  detectedAt: z.string(),
  whitelisted: z.boolean(),
  uploaded: z.boolean(),
  uploadedAt: z.string().nullish(),
  videoId: z.string().nullish(),
  videoUrl: z.string().nullish(),
  customTitle: z.string().nullish(),
  uploadable: z.boolean().default(false),
  customDescription: z.string().nullish(),
  customTitleEn: z.string().nullish(),
  customDescriptionEn: z.string().nullish(),
  /** ISO 639 code the YouTube video is marked with. */
  language: z.string().default('hu'),
  uploads: z.array(RecordingUploadSchema).default([]),
  createdAt: z.string(),
  updatedAt: z.string(),
});

export type Recording = z.infer<typeof RecordingSchema>;

export const CreateRecordingPayloadSchema = z.object({
  file_path: z.string().min(1),
  file_name: z.string().min(1),
  file_size: z.number().int().nonnegative().optional(),
  duration_seconds: z.number().nonnegative().optional(),
  custom_title: z.string().optional(),
  custom_description: z.string().optional(),
});

export type CreateRecordingPayload = z.infer<typeof CreateRecordingPayloadSchema>;

/** A field left out keeps its value; a blank text goes back to the event's. */
export const UpdateRecordingPayloadSchema = z.object({
  custom_title: z.string().optional(),
  custom_description: z.string().optional(),
  custom_title_en: z.string().optional(),
  custom_description_en: z.string().optional(),
  language: z.string().optional(),
});

export type UpdateRecordingPayload = z.infer<typeof UpdateRecordingPayloadSchema>;

/** A stored caption track; it goes to YouTube at once, or when the upload finishes. */
export const SubtitlesResultSchema = z.object({
  language: z.string(),
  captions: z.number().int(),
  sentToYoutube: z.boolean(),
});

export type SubtitlesResult = z.infer<typeof SubtitlesResultSchema>;

export const FlagUploadItemSchema = z.object({
  recording_id: z.string().uuid(),
  custom_title: z.string().optional(),
  custom_description: z.string().optional(),
  youtube_visibility: z.enum(['private', 'unlisted', 'public']).optional(),
  facebook_visibility: z.enum(['ONLY_ME', 'FRIENDS', 'EVERYONE']).optional(),
  platforms: z.array(z.string()),
});

export type FlagUploadItem = z.infer<typeof FlagUploadItemSchema>;

export const FlagUploadRequestSchema = z.object({
  recordings: z.array(FlagUploadItemSchema),
});

export type FlagUploadRequest = z.infer<typeof FlagUploadRequestSchema>;

export const RecordingWithEventSchema = RecordingSchema.extend({
  eventTitle: z.string(),
});
export type RecordingWithEvent = z.infer<typeof RecordingWithEventSchema>;

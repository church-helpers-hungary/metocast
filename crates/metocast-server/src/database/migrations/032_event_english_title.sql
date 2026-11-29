-- ============================================================
-- 032_event_english_title.sql
-- The English title published to YouTube as the video's `en`
-- localization. `title_en` is what the operator typed or the AI
-- filled; `computed_title_en` is the line rendered from the
-- English template, stored for the same reason as `computed_title`.
-- ============================================================

ALTER TABLE events ADD COLUMN IF NOT EXISTS title_en TEXT NOT NULL DEFAULT '';
ALTER TABLE events ADD COLUMN IF NOT EXISTS computed_title_en TEXT NOT NULL DEFAULT '';

-- What a recording's YouTube video says beyond its Hungarian title and description: the English
-- ones, and the language the video is marked with (title, description and speech).
ALTER TABLE recordings
    ADD COLUMN IF NOT EXISTS custom_title_en       TEXT,
    ADD COLUMN IF NOT EXISTS custom_description_en TEXT,
    ADD COLUMN IF NOT EXISTS language              TEXT NOT NULL DEFAULT 'hu';

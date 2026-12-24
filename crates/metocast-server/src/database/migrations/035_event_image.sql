-- Whether the event's image is sent to YouTube as the broadcast's thumbnail. Off for broadcasts
-- that already exist: they may carry a thumbnail made by hand, which YouTube would not keep.
ALTER TABLE events ADD COLUMN IF NOT EXISTS youtube_image_enabled BOOLEAN NOT NULL DEFAULT TRUE;
UPDATE events SET youtube_image_enabled = FALSE
 WHERE id IN (SELECT event_id FROM event_connections
               WHERE platform = 'youtube' AND external_id IS NOT NULL);
-- `default` follows the style chosen in the settings.
ALTER TABLE events ADD COLUMN IF NOT EXISTS image_style TEXT NOT NULL DEFAULT 'default';

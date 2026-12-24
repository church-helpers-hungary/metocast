-- A song step can open its deck at a slide other than the first, such as the last verse sung
-- after the blessing: 1 is the first slide, -1 the last one with text. NULL is the first.
ALTER TABLE event_order_items
  ADD COLUMN start_slide INT CHECK (start_slide <> 0);

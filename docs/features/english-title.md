# English title on YouTube

Every event can have an **English title** next to its Hungarian one. Metocast publishes it as the
YouTube video's English (`en`) title. YouTube shows it to viewers whose YouTube language is
English, and everyone else still sees the Hungarian title. Together with the English
[live captions](../../README.md#live-english-transcript-and-captions), this lets English speakers find the
service and follow it.

## Use it

**Mac, iPhone and iPad:** in the event editor, type the **English Title**, or press **Translate**
to fill it from the Hungarian title. You can edit what the AI wrote before you save. The line
under the fields shows the English title YouTube will get.

**Sanctum:** the event editor has the same **English title** field and **Translate** button, under
the event title.

- The English title is built from the **English title template** in the same way the Hungarian
  title is built from the title template: the date, the English title, the readings and the
  speaker. Change it under **Settings → Slides & Events** (Apple app) or **Settings → Events**
  (Sanctum). The default is
  `{date|YYYY-MM-DD} {title}[ | Text: {textus}][ | Reading: {leckio}][ | {speaker}]`, where
  `{title}` is the English title. Bible references are published as they were typed.
- **Translate** sends the Hungarian title to OpenAI's `gpt-5-mini`. It uses the API key of the
  **OpenAI Translation** connector, so it needs no new setup, and it costs a fraction of a cent.
- With no English title, the video gets no English title. Clearing the field removes the one
  already on YouTube.
- An event saved by a client that doesn't know about English titles, such as the classic UI, keeps
  the English title it had.

## How it reaches YouTube

Each time the broadcast is scheduled or updated, Metocast sets the YouTube broadcast's default
language and audio language to Hungarian and its `en` title to the English line. YouTube's
broadcast API has no languages, so this is a second call on the broadcast's video
(`videos.update` with `localizations`). It keeps the video's description (the English one too), tags
and category, and any other languages set in YouTube Studio. The YouTube login Metocast already has allows this, so
nobody has to sign in again.

If only the English title fails, the broadcast is still scheduled and the server logs a warning
(`YouTube English title not set`). The next edit to the event tries again.

An uploaded recording is a video of its own. It gets the event's English title when it is uploaded,
and can have its own: see [YouTube video of a recording](youtube-video.md).

## Entry points

| Does                        | REST                                                                               | MCP tool                                                             |
| --------------------------- | ---------------------------------------------------------------------------------- | -------------------------------------------------------------------- |
| Save the English title      | `POST /api/events`, `PUT /api/events/{id}` with `title_en` and `computed_title_en` | `events_create`, `events_update`                                     |
| Read it                     | `GET /api/events/{id}`: `titleEn`, `computedTitleEn`                               | `events_get`                                                         |
| Translate a title           | `POST /api/events/translate-title` `{ title }` → `{ titleEn }`                     | `events_translate_title` (destructive: it sends the title to OpenAI) |
| Read the English template   | `GET /api/settings/title-template-en`                                              | `settings_title_template_en_get`                                     |
| Change the English template | `PUT /api/settings/title-template-en` `{ template }`                               | `settings_title_template_en_set`                                     |

WebSocket: `events.create` and `events.update` take `title_en` and `computed_title_en`. Left out
of an update, both keep their stored values.

Refusals from translate:

- `400` with `title_empty` for a blank title.
- `400` with `transcription_not_configured` when OpenAI has no key.
- `502` when OpenAI fails or sends back an unusable answer. `error` says why.

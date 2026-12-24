# Event image

Every event has a picture with its title, preacher, Bible readings, date and the church's logo. You
see it while you schedule the event, and YouTube gets it as the broadcast's thumbnail. Metocast draws
it from the event, so it always shows what the event says now.

## Styles

| Style         | Looks                                                                   |
| ------------- | ----------------------------------------------------------------------- |
| `panel-dark`  | The text on a dark panel beside the month's photo. The standard style   |
| `panel-light` | The same on a white panel                                               |
| `plain-light` | Large type on white, no photo. For long titles, or when a photo is busy |
| `plain-dark`  | The same on black                                                       |

- The photo is the month's one from the [welcome screen](welcome-screen.md), with any replacement you
  uploaded.
- Dark styles use the welcome screen's logo. Light styles use the **logo for light backgrounds**; until
  you upload one, that is the welcome screen's uploaded logo, or the built-in one in dark lettering.
- What an event doesn't have (a preacher, a reading) is left out and the title takes the room. A long
  title gets smaller type and never breaks inside a word; one that still doesn't fit ends in "…".

## Use it

- **Mac and iPhone:** the **Event Image** section, in a new event and on an event's page. Choose the
  **Style**, or leave **As in Settings**. **Save Image** writes a JPEG, an 8K JPEG or an SVG.
- **Sanctum:** the **Event image** section of the event editor, with the same choices.
- **For every event:** Mac and iPhone **Settings → Slides & Events**, or Sanctum **Settings → Event
  settings**: the style of events that don't choose their own, and whether YouTube gets the images.
- **Logo for light backgrounds:** Mac and iPhone **Presentation → Presentation Settings → Welcome
  Screen**. The OBS caption bar shows it too.

Classic has no preview; its events get their image all the same.

## YouTube

The image is sent when the broadcast is scheduled, and again after a save that changes the picture. It
is not sent:

- when **Use as YouTube Thumbnail** is off for the event, or the images are off in the settings;
- to broadcasts that were scheduled before this feature came, or made in YouTube Studio. They may have a
  thumbnail made by hand, which YouTube would not keep. Turn the event's switch on to send it.

Custom thumbnails need a YouTube channel verified by phone. When YouTube refuses the image, the
broadcast is still scheduled and the event says why; saving the event tries again. Turning the switch
off later leaves the thumbnail YouTube already has.

## Sizes

The image is 1280×720, YouTube's thumbnail size. `width` draws it up to 7680×4320 (8K). The text and an
SVG logo stay sharp at any size; the photo is stored at 1920×1080 and is enlarged above that. The SVG has
its text as outlines, so it needs no font.

## With an AI agent

`events_image_get` and `events_image_preview` show the agent the picture itself. The tools ask it to look
at the image after scheduling an event and, when the panel is too busy (a long title set small, a restless
photo), to ask you before switching to a plain style. The `prepare_service` prompt includes this step.

## Entry points

| Does                                    | REST                                                        | MCP tool                                                                        |
| --------------------------------------- | ----------------------------------------------------------- | ------------------------------------------------------------------------------- |
| Get an event's image                    | `GET /api/events/{id}/image`                                | `events_image_get`                                                              |
| Draw one without saving                 | `POST /api/events/image`                                    | `events_image_preview`                                                          |
| Set an event's style and YouTube switch | `PUT /api/events/{id}`                                      | `events_update` (`image_style`, `youtube_image_enabled`)                        |
| Read or change the settings             | `GET`, `PUT /api/settings/event-image`                      | `settings_event_image_get`, `settings_event_image_set`                          |
| Logo for light backgrounds              | `GET`, `PUT`, `DELETE /api/presenter/welcome/logo-on-light` | `presenter_welcome_logo_on_light_set`, `presenter_welcome_logo_on_light_remove` |

Both image routes take `?format=svg` and `?width=` (320 to 7680). Over the WebSocket, `events.create` and
`events.update` take `image_style` and `youtube_image_enabled`. Why YouTube refused an image is in the
YouTube connection's `extra.imageError`.

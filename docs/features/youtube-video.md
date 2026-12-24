# YouTube video of a recording

A recording's title, description, language and captions can be changed in Metocast at any time:
before its upload, while it runs, or after the video is on YouTube. Nothing has to be uploaded
again, and nobody has to open YouTube Studio.

## Use it

**Mac, iPhone and iPad:** open the event, and under **Recordings** press **YouTube Video…**.

**Sanctum:** open the event, and under **Recording** press **YouTube…** next to the file.

### Title, description and language

- Fill in the title and description, and the English ones. Chapters are lines in the description
  that start with a time, the first of them `00:00`.
- A blank field uses the event's text, shown in grey. There is no English description on an event,
  so that one only comes from here.
- **Video language** marks the title, description and speech of this one video, Hungarian unless
  you change it. The channel's default is not touched.
- **Update on YouTube** saves and sends everything to the video. Before the upload has finished the
  button is **Save**: what you save goes up with the video, also when the upload is already running.
- What is blank in Metocast stays as it is on YouTube, so a text typed in YouTube Studio is only
  replaced by another text. Tags, category and other languages are always kept.

When you change an **event's description** and its recording is already on YouTube, Metocast asks
whether to update the video too. That sends the title and language as well. A recording with its own description is left alone.

### Captions from a file

Choose the **Caption language** and add an `.srt` or `.vtt` file. It replaces the video's captions in
that language, including a track added in YouTube Studio, but not YouTube's automatic one. **Shift**
moves every caption by that many seconds (negative is earlier). Captions outside the recording are
cut off. Before the upload has finished the file is kept, and goes up with the video.
If YouTube refuses it then, a notification says so.

### Captions from the live transcript

**English captions from the live transcript** turns the [stored transcript](transcripts.md) into the
video's English captions. Nothing is sent to OpenAI, so it costs nothing and works without credit.

- Metocast takes the lines spoken while the recording ran, from every transcript session of that
  time, and uses the AI-cleaned text where there is one.
- The recording's start is worked out from when its file was last written and its length. Pausing
  the recorder is not known, so captions after a pause come early or late.
- **Live translation delay** is how far the translation trails the speech. Left blank it is the lag
  in the OpenAI settings (3.2 s unless changed). If the captions come late on the video, raise it and
  run it again; the new captions replace the old ones.
- It works for files recorded by OBS or the RØDECaster. A file added by hand
  may be an edited export, and one made on the Media page was cut, so its
  start is unknown: drop the transcript on the [Media page](media.md#transcripts) instead.

### AI captions, and when they fail

**English captions with AI** plays the file to OpenAI, as **Caption finished uploads** does by itself.
OpenAI's API does not give the account's balance, so **Check the credit at OpenAI** opens its billing
page.

- No credit left, a rejected key or no key stops the job at once. It is not tried again by itself,
  and the error is shown right away, as a notification and on this page.
- **Try AI captions again** (or **Retry**) starts it again, once the account has credit.
- When a live transcript covers the recording, the notification says so. In Sanctum it has a **Use
  live transcript** button. English captions added this way remove the failed job.
- Other failures, such as a dropped connection, are still tried up to five times.

## Entry points

| Does                              | REST                                                                                                                                         | MCP tool                                             |
| --------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------- |
| Store the texts and language      | `PUT /api/recordings/{id}` `{ custom_title, custom_description, custom_title_en, custom_description_en, language }`; every field is optional | `recordings_update`                                  |
| Send them to the uploaded video   | `POST /api/recordings/{id}/youtube` → `{ videoId }`                                                                                          | `recordings_youtube_update` (destructive)            |
| Add a caption file                | `POST /api/recordings/{id}/subtitles` `{ language, text, offset_seconds }`; `text` is the file's content                                     | `recordings_subtitles_add` (destructive)             |
| Captions from the live transcript | `POST /api/recordings/{id}/subtitles/from-transcript` `{ delay_seconds }`                                                                    | `recordings_subtitles_from_transcript` (destructive) |
| Make AI captions                  | `POST /api/recordings/{id}/captions`                                                                                                         | `recordings_captions_create`                         |
| Try a failed job again            | `GET /api/queues/captions/jobs`, then `POST /api/jobs/{id}/retry`                                                                            | `queues_jobs_list`, `jobs_retry`                     |

Both caption calls answer `{ language, captions, sentToYoutube }`. `sentToYoutube` is `false` while
the recording has no video.

WebSocket push: `captions.job.state` `{ jobId, recordingId, state, progress, error, liveTranscript }`.
`liveTranscript` is `true` on a failure that the live transcript can stand in for.

Refusals:

- `409` with `not_uploaded` or `youtube_not_connected` when there is no video to update.
- `409` with `captions_running` for English captions while AI captions are being made.
- `409` with `no_live_transcript` or `recording_start_unknown`.
- `400` with `language_invalid`, `subtitles_outside_recording`, or what is wrong with the file.
- `502` when YouTube refuses. `error` is YouTube's reason, and the captions stay stored.

Sending captions needs a YouTube sign-in made since Metocast asks for that permission
(`youtube.force-ssl`). If it is missing, the error says to reconnect YouTube.

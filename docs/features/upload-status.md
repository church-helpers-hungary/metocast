# Upload status in the Apple app

Uploads of a full service run for hours (17–46 GB is common), so the Mac and iPhone app show every
YouTube and Facebook upload the server is doing, however it was started: from the app, the web UI,
the REST API or MCP. Progress moves live from the server's `upload.progress` push; nothing has to be
reopened.

## Where it shows

- **Toolbar (Mac).** While an upload is waiting, running, paused or failed (failures from the last
  two days), a button sits beside the media-job ring on every page. It is a progress ring while a
  file is going up, and a red cloud when an upload failed or stalled. Click it for the list.
- **Event page → Recordings.** Each recording lists the platforms it was flagged for, each with its
  state (Waiting, Uploading, Paused, Done, Failed), a progress bar with the bytes sent of the total,
  the **Watch** link when it is done, and the error when it failed.
- **Media page → Finished.** A finished job's card reads its recording from the server, so a job
  started over the API or MCP shows the event it was filed under and its uploads, not "Assign this
  file to an event to upload it".
- **Server Tools → Uploads.** The newest 100 recordings that have an upload, across all events, with
  the same rows, above the upload queue and its failed jobs.
- **Notifications.** One when an upload starts, one when it finishes (with the video link) and one
  when it fails (with the error). Finished and failed also post a system notification.

## A stalled or failed upload

An upload still `uploading` that has sent nothing for **10 minutes** is marked *Nothing sent for 10
minutes*, turns orange, and posts one notification. A failed upload is marked red with the server's
error (for example `upload_chunk: unexpected status 404`).

Both get a button: **Retry** for a failed upload, **Resume** for a stalled one. It flags that
platform for the recording again, which puts the upload back to `pending` (a completed upload is
never reset), then runs the upload cycle at once. The cycle picks up `pending`, `paused` and
`uploading` rows and continues a resumable upload from where the platform stopped it.

## Entry points

| Does                                     | REST                                           | WebSocket                                                  | MCP tool                 |
| ---------------------------------------- | ---------------------------------------------- | ---------------------------------------------------------- | ------------------------ |
| List recordings and their uploads        | `GET /api/recordings` (`filter=in_progress`…)  | `recordings.list_all`                                      | `recordings_list_all`    |
| An event's recordings and their uploads  | `GET /api/events/{id}/recordings`              | `recordings.list`                                          | `recordings_list`        |
| Flag (or re-flag) platforms for a file   | `POST /api/events/{id}/recordings/flag-upload` | `recordings.flag_upload`                                   | `recordings_flag_upload` |
| Run the upload cycle now                 | `POST /api/uploads/trigger`                    | `uploads.trigger`                                          | `uploads_trigger`        |
| Follow progress, completion and failures | —                                              | push `upload.progress`, `upload.completed`, `upload.failed` | `events_poll`            |

<script lang="ts">
  // What a recording's YouTube video says, and its captions, before or after the upload.
  import { untrack } from 'svelte';
  import { _ } from 'svelte-i18n';
  import { Button, FormField, Select, Sheet, TextArea, TextField } from '@metocast/design-system';
  import {
    addRecordingSubtitles,
    generateRecordingCaptions,
    listJobs,
    openExternal,
    retryJob,
    subtitlesFromTranscript,
    updateRecording,
    updateYoutubeVideo,
  } from '@metocast/core-client';
  import type { Job } from '@metocast/core-client/schemas/queue';
  import type { Recording, SubtitlesResult } from '@metocast/core-client/schemas/recording';
  import { live } from '$lib/live.svelte';
  import { notify } from '$lib/notifications.svelte';
  import { refusal } from '$lib/refusal';

  const BILLING = 'https://platform.openai.com/settings/organization/billing/overview';

  interface Props {
    recording: Recording;
    /** The event's own texts, used where the recording has none. */
    title: string;
    titleEn: string;
    description: string;
    onclose: () => void;
    onsaved: (recording: Recording) => void;
  }

  let { recording, title, titleEn, description, onclose, onsaved }: Props = $props();

  let open = $state(true);
  let busy = $state('');
  // Shown here too: the sheet covers the notification.
  let result = $state<{ from: string; ok: boolean; text: string } | null>(null);
  // The fields start from the recording and are the operator's from then on.
  let form = $state(
    untrack(() => ({
      custom_title: recording.customTitle ?? '',
      custom_description: recording.customDescription ?? '',
      custom_title_en: recording.customTitleEn ?? '',
      custom_description_en: recording.customDescriptionEn ?? '',
      language: recording.language,
    })),
  );
  let captionLanguage = $state('en');
  let offset = $state('0');
  let delay = $state('');
  let job = $state<Job | null>(null);
  let picker = $state<HTMLInputElement>();

  const uploaded = $derived(
    recording.uploads.some((u) => u.platform === 'youtube' && u.state === 'completed'),
  );
  /** Only video and AAC files can be decoded for AI captions. */
  const decodable = $derived(/\.(mov|mp4|m4a)$/i.test(recording.filePath));
  const languages = $derived(
    [...new Set(['hu', 'en', recording.language])].map((value) => ({
      value,
      label: value === 'hu' || value === 'en' ? $_(`video.language.${value}`) : value,
    })),
  );
  const offsetSeconds = $derived(seconds(offset));
  const delaySeconds = $derived(seconds(delay));

  /** `2.5` or `2,5`; `null` when it is not a number. */
  function seconds(text: string): number | null {
    const value = Number(text.trim().replace(',', '.'));
    return Number.isFinite(value) ? value : null;
  }

  function report(ok: boolean, text: string, body?: string) {
    notify({
      tier: ok ? 'ok' : 'error',
      kind: $_('video.title'),
      source: 'YouTube',
      title: text,
      ...(body ? { body } : {}),
    });
  }

  async function act(name: string, run: () => Promise<string>) {
    busy = name;
    result = null;
    try {
      const text = await run();
      result = { from: name, ok: true, text };
      report(true, text);
    } catch (e) {
      const why = refusal(e);
      result = { from: name, ok: false, text: `${$_('video.failed')}: ${why}` };
      report(false, $_('video.failed'), why);
    } finally {
      busy = '';
      await loadJob();
    }
  }

  const save = () =>
    act('save', async () => {
      onsaved(await updateRecording(recording.id, form));
      if (!uploaded) return $_('video.saved');
      await updateYoutubeVideo(recording.id);
      return $_('video.updated');
    });

  const kept = (result: SubtitlesResult) =>
    $_(result.sentToYoutube ? 'video.captionsSent' : 'video.captionsKept', {
      values: { count: result.captions },
    });

  /** Older subtitle editors save Hungarian as Windows-1250, not UTF-8. */
  async function readText(file: File): Promise<string> {
    const bytes = await file.arrayBuffer();
    try {
      return new TextDecoder('utf-8', { fatal: true }).decode(bytes);
    } catch {
      return new TextDecoder('windows-1250').decode(bytes);
    }
  }

  function chooseFile(event: { currentTarget: HTMLInputElement }) {
    const input = event.currentTarget;
    const file = input.files?.[0];
    input.value = '';
    if (!file) return;
    void act('file', async () =>
      kept(
        await addRecordingSubtitles(
          recording.id,
          captionLanguage,
          await readText(file),
          offsetSeconds ?? 0,
        ),
      ),
    );
  }

  const fromTranscript = () =>
    act('transcript', async () =>
      kept(
        await subtitlesFromTranscript(
          recording.id,
          delay.trim() ? (delaySeconds ?? undefined) : undefined,
        ),
      ),
    );

  const generate = () =>
    act('ai', async () => {
      if (job?.status === 'dead') await retryJob(job.id);
      else await generateRecordingCaptions(recording.id);
      return $_('editor.captionsQueued');
    });

  async function loadJob() {
    const jobs = await listJobs('captions').catch(() => []);
    job =
      jobs.find((j) => j.payload.recording_id === recording.id && j.status !== 'succeeded') ?? null;
  }

  // Read again whenever a caption job reports.
  $effect(() => {
    if (live.captionsJob === null || live.captionsJob.recordingId === recording.id) void loadJob();
  });
</script>

{#snippet outcome()}
  {#if result}
    <p class={result.ok ? 'note' : 'error'} role={result.ok ? 'status' : 'alert'}>{result.text}</p>
  {/if}
{/snippet}

<Sheet
  bind:open
  title={$_('video.title')}
  eyebrow={recording.fileName}
  grabberLabel={$_('video.close')}
  {onclose}
>
  <div class="body">
    <FormField label={$_('video.titleHu')} hint={$_('video.blankTitle')}>
      {#snippet children({ controlId, describedby })}
        <TextField
          id={controlId}
          {describedby}
          bind:value={form.custom_title}
          placeholder={title}
        />
      {/snippet}
    </FormField>
    <FormField label={$_('video.descriptionHu')}>
      {#snippet children({ controlId, describedby })}
        <TextArea
          id={controlId}
          {describedby}
          rows={7}
          bind:value={form.custom_description}
          placeholder={description || $_('video.chapters')}
        />
      {/snippet}
    </FormField>
    <FormField label={$_('video.titleEn')}>
      {#snippet children({ controlId, describedby })}
        <TextField
          id={controlId}
          {describedby}
          bind:value={form.custom_title_en}
          placeholder={titleEn}
        />
      {/snippet}
    </FormField>
    <FormField label={$_('video.descriptionEn')}>
      {#snippet children({ controlId, describedby })}
        <TextArea
          id={controlId}
          {describedby}
          rows={7}
          bind:value={form.custom_description_en}
          placeholder={$_('video.chapters')}
        />
      {/snippet}
    </FormField>
    <FormField label={$_('video.languageLabel')} hint={$_('video.languageHint')}>
      {#snippet children({ controlId, describedby })}
        <Select id={controlId} {describedby} options={languages} bind:value={form.language} />
      {/snippet}
    </FormField>
    <Button variant="primary" block loading={busy === 'save'} disabled={!!busy} onclick={save}>
      {$_(uploaded ? 'video.update' : 'video.save')}
    </Button>
    {#if result?.from === 'save'}{@render outcome()}{/if}
    {#if !uploaded}<p class="note">{$_('video.notUploaded')}</p>{/if}

    <h3>{$_('video.captions')}</h3>
    {#if job?.status === 'dead'}
      <p class="error" role="alert">
        {$_('video.aiFailed', { values: { error: job.lastError ?? '' } })}
      </p>
    {:else if job}
      <p class="note">{$_('video.aiRunning')}</p>
    {/if}

    <div class="pair">
      <FormField label={$_('video.captionLanguage')}>
        {#snippet children({ controlId, describedby })}
          <Select id={controlId} {describedby} options={languages} bind:value={captionLanguage} />
        {/snippet}
      </FormField>
      <FormField
        label={$_('video.offset')}
        error={offsetSeconds === null ? $_('video.notNumber') : ''}
      >
        {#snippet children({ controlId, describedby, invalid })}
          <TextField id={controlId} {describedby} {invalid} bind:value={offset} />
        {/snippet}
      </FormField>
    </div>
    <input
      bind:this={picker}
      type="file"
      accept=".srt,.vtt"
      hidden
      aria-label={$_('video.chooseFile')}
      onchange={chooseFile}
    />
    <Button
      block
      loading={busy === 'file'}
      disabled={!!busy || offsetSeconds === null}
      onclick={() => picker?.click()}>{$_('video.chooseFile')}</Button
    >

    <FormField
      label={$_('video.delay')}
      hint={$_('video.delayHint')}
      error={delaySeconds === null ? $_('video.notNumber') : ''}
    >
      {#snippet children({ controlId, describedby, invalid })}
        <TextField id={controlId} {describedby} {invalid} bind:value={delay} />
      {/snippet}
    </FormField>
    <Button
      block
      loading={busy === 'transcript'}
      disabled={!!busy || delaySeconds === null}
      onclick={fromTranscript}>{$_('video.fromTranscript')}</Button
    >
    {#if decodable && (!job || job.status === 'dead')}
      <Button block loading={busy === 'ai'} disabled={!!busy} onclick={generate}>
        {$_(job ? 'video.aiRetry' : 'video.ai')}
      </Button>
      <!-- OpenAI's API does not give the balance; only its own page shows it. -->
      <Button variant="quiet" compact onclick={() => void openExternal(BILLING)}>
        {$_('video.billing')}
      </Button>
    {/if}
    {#if result?.from !== 'save'}{@render outcome()}{/if}
  </div>
</Sheet>

<style>
  .body {
    display: grid;
    gap: 14px;
    padding: 16px 20px 32px;
    overflow-y: auto;
  }
  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  h3 {
    margin: 12px 0 0;
    font-family: var(--font-display);
  }
  .note,
  .error {
    margin: 0;
    color: var(--text-muted);
  }
  .error {
    color: var(--status-error);
  }
</style>

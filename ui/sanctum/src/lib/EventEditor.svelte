<script lang="ts">
  import { onMount } from 'svelte';
  import { get } from 'svelte/store';
  import { _, locale } from 'svelte-i18n';
  import {
    PageHeader,
    FormSection,
    TextArea,
    TextField,
    NativeDateInput,
    ReferenceInput,
    Segmented,
    Select,
    ToggleRow,
    StickyActionBar,
    Skeleton,
    List,
    Row,
    StatusDot,
    Badge,
    Button,
    Tooltip,
    Icon,
    Dialog,
  } from '@metocast/design-system';
  import type { ReferenceResult } from '@metocast/design-system';
  import {
    getEvent,
    listEvents,
    createEvent,
    updateEvent,
    createEventSlides,
    bibleApi,
    listJobs,
    listCronJobs,
    openExternal,
    getTitleTemplate,
    getTitleTemplateEn,
    translateEventTitle,
    listRecordings,
    updateYoutubeVideo,
    renderTitle,
    DEFAULT_TITLE_TEMPLATE,
    DEFAULT_TITLE_TEMPLATE_EN,
  } from '@metocast/core-client';
  import { ImageStyleSchema } from '@metocast/core-client/schemas/event';
  import type {
    Event,
    BibleVerse,
    EventConnection,
    ImageStyle,
  } from '@metocast/core-client/schemas/event';
  import type { Job } from '@metocast/core-client/schemas/queue';
  import type { CronJob } from '@metocast/core-client';
  import type { Recording } from '@metocast/core-client/schemas/recording';
  import { nextSundayAt } from '@metocast/core-client/utils/next-sunday';
  import { live } from '$lib/live.svelte';
  import { goto } from '$app/navigation';
  import { resolve } from '$app/paths';
  import { notify } from '$lib/notifications.svelte';
  import { dateLong, toDateInput, toTimeInput, fromDateTimeInput } from '$lib/format';
  import NotifBell from '$lib/NotifBell.svelte';
  import TitlePreview from '$lib/TitlePreview.svelte';
  import EventImagePreview from '$lib/EventImagePreview.svelte';
  import RecordingVideo from '$lib/RecordingVideo.svelte';
  import { refusal } from '$lib/refusal';

  let { eventId }: { eventId?: string } = $props();

  const TITLE_LIMIT = 100;
  const DESC_LIMIT = 5000;
  const TRANSLATION = 'RUF_v2';

  interface RefData {
    ref: string;
    invalid?: boolean;
    translation?: string;
    verses: BibleVerse[];
  }

  let loading = $state(false);
  let previewHeight = $state(0);
  let title = $state('');
  let titleEn = $state('');
  let translating = $state(false);
  let date = $state('');
  let time = $state('');
  let speaker = $state('');
  let description = $state('');
  let privacy = $state<'public' | 'unlisted' | 'private'>('public');
  let autoUpload = $state(true);
  let imageStyle = $state<ImageStyle>('default');
  let sendImage = $state(true);
  let textus = $state('');
  let leckio = $state('');
  let textusData = $state<RefData | null>(null);
  let leckioData = $state<RefData | null>(null);
  let existingConnections = $state<Event['connections']>([]);
  let template = $state(DEFAULT_TITLE_TEMPLATE);
  let templateEn = $state(DEFAULT_TITLE_TEMPLATE_EN);
  let recordings = $state<Recording[]>([]);

  /** The recording whose YouTube video is being edited. */
  let editing = $state<Recording | null>(null);

  // Videos already on YouTube with the event's old description; asked about after a save.
  let storedDescription = '';
  let behind = $state<Recording[]>([]);
  let updatingVideos = $state(false);

  const showsEventDescription = (recording: Recording) =>
    !recording.customDescription &&
    recording.uploads.some((u) => u.platform === 'youtube' && u.state === 'completed');

  async function updateVideos() {
    updatingVideos = true;
    try {
      for (const recording of behind) await updateYoutubeVideo(recording.id);
      notify({
        tier: 'ok',
        kind: $_('video.title'),
        source: 'YouTube',
        title: $_('video.updated'),
      });
    } catch (e) {
      notify({
        tier: 'error',
        kind: $_('video.title'),
        source: 'YouTube',
        title: $_('video.failed'),
        body: refusal(e),
      });
    }
    goto(resolve('/events'));
  }
  let pastSpeakers = $state<string[]>([]);

  const speakers = $derived(
    pastSpeakers
      .filter((s, i) => pastSpeakers.indexOf(s) === i)
      .sort(
        (a, b) =>
          pastSpeakers.filter((s) => s === b).length - pastSpeakers.filter((s) => s === a).length,
      ),
  );

  const loc = $derived($locale ?? 'en');

  // Hard cap the title as the reference does, without dropping what the user typed elsewhere.
  $effect(() => {
    if (title.length > TITLE_LIMIT) title = title.slice(0, TITLE_LIMIT);
  });

  const autoTitle = $derived(
    renderTitle(
      template,
      {
        date: date ? new Date(fromDateTimeInput(date, time)) : null,
        title,
        textus,
        leckio,
        speaker,
      },
      loc,
    ),
  );
  const image = $derived({
    title,
    speaker,
    dateTime: fromDateTimeInput(date, time),
    textus,
    leckio,
    style: imageStyle,
  });
  const imageStyles = $derived(
    ImageStyleSchema.options.map((value) => ({ value, label: $_(`eventImage.styles.${value}`) })),
  );
  /** Why YouTube doesn't have the image, from the last save. */
  const imageError = $derived.by(() => {
    const reason = existingConnections.find((c) => c.platform === 'youtube')?.extra?.['imageError'];
    if (typeof reason !== 'string') return '';
    const key = `eventImage.errors.${reason}`;
    const known = $_(key);
    return $_('eventImage.notSent', { values: { reason: known === key ? reason : known } });
  });
  const titleRemaining = $derived(TITLE_LIMIT - autoTitle.length);
  // No English title means no English line, so the video gets no `en` localization.
  const autoTitleEn = $derived(
    titleEn.trim()
      ? renderTitle(
          templateEn,
          {
            date: date ? new Date(fromDateTimeInput(date, time)) : null,
            title: titleEn,
            textus,
            leckio,
            speaker,
          },
          'en',
        )
      : '',
  );

  async function translate() {
    if (!title.trim() || translating) return;
    translating = true;
    try {
      titleEn = await translateEventTitle(title.trim());
    } catch (e) {
      notify({
        tier: 'error',
        kind: 'Event',
        source: 'Core',
        title: $_('editor.translateFailed'),
        body: e instanceof Error ? e.message : String(e),
      });
    } finally {
      translating = false;
    }
  }
  const fields = $derived([
    { key: 'date', on: !!date },
    { key: 'textus', on: !!textus.trim() },
    { key: 'title', on: !!title.trim() },
    { key: 'speaker', on: !!speaker.trim() },
  ]);

  function toResult(data: RefData | null): ReferenceResult | null {
    if (!data) return null;
    if (data.invalid) return { invalid: true };
    return {
      verses: data.verses.map((v) => ({ n: `${v.chapter}:${v.verse}`, text: v.text })),
      translation: data.translation,
    };
  }
  const textusResult = $derived(toResult(textusData));
  const leckioResult = $derived(toResult(leckioData));

  function statusMessage(data: RefData | null): string {
    if (!data || data.invalid || data.verses.length === 0) return '';
    return $_('editor.verseCount', { values: { n: data.verses.length, t: data.translation } });
  }

  // A debounced lookup that ignores its own stale responses, so a slower earlier
  // request can never overwrite a newer one (task 7.6).
  function makeLookup(set: (d: RefData | null) => void) {
    let seq = 0;
    let timer: ReturnType<typeof setTimeout>;
    return (ref: string) => {
      clearTimeout(timer);
      const q = ref.trim();
      if (!q) {
        set(null);
        return;
      }
      const my = ++seq;
      timer = setTimeout(async () => {
        try {
          const { verses } = await bibleApi.fetchVerses(q, TRANSLATION);
          if (my !== seq) return;
          set(
            verses.length
              ? { ref: q, translation: TRANSLATION, verses }
              : { ref: q, invalid: true, verses: [] },
          );
        } catch {
          if (my !== seq) return;
          set({ ref: q, invalid: true, verses: [] });
        }
      }, 500);
    };
  }
  const lookupTextus = makeLookup((d) => (textusData = d));
  const lookupLeckio = makeLookup((d) => (leckioData = d));

  $effect(() => lookupTextus(textus));
  $effect(() => lookupLeckio(leckio));

  const privacyOptions = $derived([
    {
      value: 'public' as const,
      label: $_('editor.privacy.public'),
      glyph: '◉',
      hint: $_('editor.privacy.publicHint'),
    },
    {
      value: 'unlisted' as const,
      label: $_('editor.privacy.unlisted'),
      glyph: '◐',
      hint: $_('editor.privacy.unlistedHint'),
    },
    {
      value: 'private' as const,
      label: $_('editor.privacy.private'),
      glyph: '○',
      hint: $_('editor.privacy.privateHint'),
    },
  ]);

  onMount(async () => {
    listCronJobs()
      .then((all) => (cronJobs = all))
      .catch(() => (cronJobs = null));
    listEvents()
      .then((events) => (pastSpeakers = events.map((e) => e.speaker.trim()).filter(Boolean)))
      .catch(() => {});
    template = (await getTitleTemplate().catch(() => null))?.template || DEFAULT_TITLE_TEMPLATE;
    templateEn =
      (await getTitleTemplateEn().catch(() => null))?.template || DEFAULT_TITLE_TEMPLATE_EN;
    if (!eventId) {
      const service = nextSundayAt(10);
      title = get(_)('editor.defaultTitle');
      date = service.toLocaleDateString('en-CA');
      time = toTimeInput(service.toISOString());
      return;
    }
    loading = true;
    try {
      const [e, eventRecordings] = await Promise.all([getEvent(eventId), listRecordings(eventId)]);
      recordings = eventRecordings;
      title = e.title;
      titleEn = e.titleEn;
      date = toDateInput(e.dateTime);
      time = toTimeInput(e.dateTime);
      speaker = e.speaker;
      description = e.description;
      storedDescription = e.description;
      autoUpload = e.autoUploadEnabled;
      imageStyle = e.imageStyle;
      sendImage = e.youtubeImageEnabled;
      existingConnections = e.connections;
      jobs = await listJobs('platform_sync').catch(() => []);
      const yt = e.connections.find((c) => c.platform === 'youtube');
      if (
        yt?.privacyStatus === 'unlisted' ||
        yt?.privacyStatus === 'private' ||
        yt?.privacyStatus === 'public'
      )
        privacy = yt.privacyStatus;
      const t = e.bibleReferences.find((r) => r.type === 'textus');
      const l = e.bibleReferences.find((r) => r.type === 'leckio');
      if (t) {
        textus = t.reference;
        textusData = { ref: t.reference, translation: t.translation, verses: t.verses };
      }
      if (l) {
        leckio = l.reference;
        leckioData = { ref: l.reference, translation: l.translation, verses: l.verses };
      }
    } catch {
      notify({ tier: 'error', kind: 'Event', source: 'Core', title: $_('editor.loadFailed') });
    } finally {
      loading = false;
    }
  });

  const PLATFORMS = [
    {
      id: 'youtube',
      label: 'YouTube',
      link: (c: EventConnection) =>
        c.externalId
          ? `https://studio.youtube.com/video/${c.externalId}/livestreaming`
          : c.streamUrl,
    },
    { id: 'facebook', label: 'Facebook', link: (c: EventConnection) => c.eventUrl },
  ] as const;

  const CONNECTOR_TONE = {
    connected: 'ok',
    connecting: 'warn',
    error: 'error',
    disconnected: 'off',
  } as const;

  const STATUS_TONE = {
    not_scheduled: 'off',
    scheduled: 'ok',
    starting: 'warn',
    live: 'live',
    ended: 'neutral',
    failed: 'error',
  } as const;

  let jobs = $state<Job[]>([]);

  // The server's scheduled jobs; null until loaded or when they can't be, so no hint shows.
  let cronJobs = $state<CronJob[] | null>(null);
  const cronHint = $derived.by(() => {
    if (!cronJobs) return null;
    const enabled = cronJobs.filter((j) => j.enabled);
    const pulls = enabled.some((j) => j.pullYoutube);
    const uploads = enabled.some((j) => j.autoUpload) || !autoUpload;
    if (pulls && uploads) return null;
    return pulls ? 'upload' : uploads ? 'pull' : 'both';
  });

  const statusTone = (s: string) => STATUS_TONE[s as keyof typeof STATUS_TONE];
  // A state the server adds later shows through raw rather than as a missing key.
  const statusLabel = (s: string) => (statusTone(s) ? $_(`editor.platform.status.${s}`) : s);

  const platforms = $derived(
    PLATFORMS.map((p) => {
      const conn = existingConnections.find((c) => c.platform === p.id);
      return {
        id: p.id,
        label: p.label,
        connector: live.connectorStatus[p.id] ?? 'disconnected',
        status: conn?.scheduleStatus ?? 'not_scheduled',
        url: conn ? p.link(conn) : null,
      };
    }),
  );

  // The queue is the only thing that knows an edit has not reached YouTube yet:
  // schedule_status still reads 'scheduled' while the push is outstanding.
  const sync = $derived.by(() => {
    const mine = jobs.filter((j) => j.payload.event_id === eventId);
    const dead = mine.find((j) => j.status === 'dead');
    if (dead) return { tone: 'error' as const, key: 'failed', detail: dead.lastError ?? '' };
    const queued = mine.find((j) => j.status === 'pending' || j.status === 'processing');
    if (queued)
      return live.connectorStatus.youtube === 'connected'
        ? { tone: 'warn' as const, key: 'syncing', detail: '' }
        : { tone: 'off' as const, key: 'parked', detail: '' };
    const yt = existingConnections.find((c) => c.platform === 'youtube');
    if (yt?.externalId) return { tone: 'ok' as const, key: 'synced', detail: '' };
    return { tone: 'warn' as const, key: 'notScheduled', detail: '' };
  });

  function buildRefs() {
    const out: {
      type: string;
      reference: string;
      translation?: string;
      verses?: { chapter: number; verse: number; text: string }[];
    }[] = [];
    if (textusData && !textusData.invalid && textus.trim())
      out.push({
        type: 'textus',
        reference: textus.trim(),
        translation: textusData.translation,
        verses: textusData.verses.map((v) => ({
          chapter: v.chapter,
          verse: v.verse,
          text: v.text,
        })),
      });
    if (leckioData && !leckioData.invalid && leckio.trim())
      out.push({
        type: 'leckio',
        reference: leckio.trim(),
        translation: leckioData.translation,
        verses: leckioData.verses.map((v) => ({
          chapter: v.chapter,
          verse: v.verse,
          text: v.text,
        })),
      });
    return out;
  }

  function duration(seconds: number): string {
    const minutes = Math.floor(seconds / 60);
    return `${minutes}:${Math.floor(seconds % 60)
      .toString()
      .padStart(2, '0')}`;
  }

  function buildConnections() {
    const others = existingConnections.filter((c) => c.platform !== 'youtube');
    const conns = others.map((c) => ({
      platform: c.platform,
      privacy_status: c.privacyStatus ?? undefined,
    }));
    conns.push({ platform: 'youtube', privacy_status: privacy });
    return conns;
  }

  let saving = $state(false);
  const canSave = $derived(title.trim().length > 0 && !!date && !saving);

  // The core writes the decks from what is *stored*, so this only makes sense on
  // a saved event — an unsaved edit would generate the previous references.
  let generating = $state(false);
  const canGenerate = $derived(!!eventId && buildRefs().length > 0 && !generating);

  async function generateSlides() {
    if (!canGenerate || !eventId) return;
    generating = true;
    try {
      const { files } = await createEventSlides(eventId);
      notify({
        tier: 'ok',
        kind: 'Slides',
        source: 'Core',
        title: $_('editor.slides.created'),
        body: files.join('\n'),
        mono: true,
      });
    } catch (e) {
      notify({
        tier: 'error',
        kind: 'Slides',
        source: 'Core',
        title: $_('editor.slides.failed'),
        body: e instanceof Error ? e.message : String(e),
      });
    } finally {
      generating = false;
    }
  }

  async function save() {
    if (!canSave) return;
    saving = true;
    const payload = {
      title: title.trim(),
      computed_title: autoTitle,
      title_en: titleEn.trim(),
      computed_title_en: autoTitleEn,
      date_time: fromDateTimeInput(date, time),
      speaker: speaker.trim(),
      description: description.trim(),
      auto_upload_enabled: autoUpload,
      youtube_image_enabled: sendImage,
      image_style: imageStyle,
      connections: buildConnections(),
      bible_references: buildRefs(),
    };
    try {
      if (eventId) await updateEvent(eventId, payload);
      else await createEvent(payload);
      // Clearing the description leaves YouTube's as it is, so there is nothing to ask then.
      if (eventId && payload.description && payload.description !== storedDescription) {
        // Read again: an upload may have finished since the page opened. The event is saved
        // either way, so a failure here falls back to what the page knows.
        recordings = await listRecordings(eventId).catch(() => recordings);
        behind = recordings.filter(showsEventDescription);
      }
      if (!behind.length) goto(resolve('/events'));
    } catch (e) {
      // Report and keep every entered value (task 7.2).
      notify({
        tier: 'error',
        kind: 'Event',
        source: 'Core',
        title: $_('editor.saveFailed'),
        body: e instanceof Error ? e.message : undefined,
      });
      saving = false;
    }
  }
</script>

<PageHeader
  back={{ label: $_('editor.back'), href: '/events' }}
  title={eventId ? $_('editor.editTitle') : $_('editor.newTitle')}
>
  {#snippet trailing()}<NotifBell />{/snippet}
</PageHeader>

{#if loading}
  <div class="pad"><Skeleton height="120px" lines={4} /></div>
{:else}
  <div class="sticky-preview" bind:clientHeight={previewHeight}>
    <TitlePreview
      label={$_('editor.previewLabel')}
      text={autoTitle || $_('editor.previewEmpty')}
      count={`${autoTitle.length}/${TITLE_LIMIT}`}
      warn={titleRemaining < 10}
      tags={fields.map((f) => ({ key: f.key, label: $_(`editor.tag.${f.key}`), on: f.on }))}
    />
  </div>

  <form
    onsubmit={(e) => {
      e.preventDefault();
      save();
    }}
    style="--preview-h: {previewHeight}px"
  >
    <div class="main-col">
      <FormSection number="01" label={$_('editor.details')}>
        <div class="field">
          <TextArea
            bind:value={title}
            rows={3}
            label={$_('editor.eventTitle')}
            placeholder={$_('editor.titlePlaceholder')}
            invalid={titleRemaining < 0}
          />
          <small class:warn={titleRemaining < 10}>{autoTitle.length} / {TITLE_LIMIT}</small>
        </div>
        <div class="field">
          <span class="cap">{$_('editor.englishTitle')}</span>
          <div class="english">
            <TextField
              bind:value={titleEn}
              label={$_('editor.englishTitle')}
              placeholder={$_('editor.englishTitlePlaceholder')}
            />
            <Button
              variant="secondary"
              compact
              onclick={translate}
              disabled={!title.trim() || translating}
            >
              {translating ? $_('editor.translating') : $_('editor.translate')}
            </Button>
          </div>
          <small class:warn={autoTitleEn.length > TITLE_LIMIT - 10}>
            {autoTitleEn
              ? `${$_('editor.englishPreview')}: ${autoTitleEn}`
              : $_('editor.englishTitleHint')}
          </small>
        </div>
        <div class="two">
          <div class="field">
            <span class="cap">{$_('editor.date')}</span>
            <NativeDateInput
              type="date"
              bind:value={date}
              label={date ? dateLong(fromDateTimeInput(date, time), loc) : $_('editor.pickDate')}
              icon="calendar"
              accessibleName={$_('editor.date')}
            />
          </div>
          <div class="field">
            <span class="cap">{$_('editor.time')}</span>
            <NativeDateInput
              type="time"
              bind:value={time}
              label={time || $_('editor.pickTime')}
              icon="clock"
              accessibleName={$_('editor.time')}
            />
          </div>
        </div>
        <div class="field">
          <span class="cap">{$_('editor.speaker')}</span>
          <TextField
            bind:value={speaker}
            label={$_('editor.speaker')}
            placeholder={$_('editor.speakerPlaceholder')}
            suggestions={speakers}
            acceptHint={$_('editor.speakerAccept')}
          />
        </div>
      </FormSection>

      <FormSection number="02" label={$_('editor.scripture')} hint={$_('editor.scriptureHint')}>
        <ReferenceInput
          bind:value={textus}
          label={$_('editor.textus')}
          rank={$_('editor.primary')}
          placeholder={$_('editor.textusPlaceholder')}
          result={textusResult}
          statusMessage={statusMessage(textusData)}
          errorMessage={$_('editor.refNotFound')}
          notFoundLabel={$_('editor.refNotFound')}
        />
        <ReferenceInput
          bind:value={leckio}
          label={$_('editor.leckio')}
          rank={$_('editor.secondary')}
          placeholder={$_('editor.leckioPlaceholder')}
          result={leckioResult}
          statusMessage={statusMessage(leckioData)}
          errorMessage={$_('editor.refNotFound')}
          notFoundLabel={$_('editor.refNotFound')}
        />
        {#if eventId}
          <div class="slides">
            <Button variant="secondary" compact onclick={generateSlides} disabled={!canGenerate}>
              {generating ? $_('editor.slides.creating') : $_('editor.slides.create')}
            </Button>
          </div>
        {/if}
      </FormSection>

      <FormSection number="03" label={$_('editor.description')} hint={$_('editor.descriptionHint')}>
        <div class="field">
          <TextArea
            bind:value={description}
            rows={5}
            label={$_('editor.description')}
            placeholder={$_('editor.descriptionPlaceholder')}
          />
          <small class:warn={description.length > DESC_LIMIT}
            >{description.length} / {DESC_LIMIT}</small
          >
        </div>
      </FormSection>
    </div>

    <aside class="publish-col">
      <FormSection number="04" label={$_('editor.privacyLabel')}>
        <Segmented
          bind:value={privacy}
          options={privacyOptions}
          label={$_('editor.privacyLabel')}
        />
        {#if cronHint}
          <p class="cron-hint">
            {$_(`editor.cronHint.${cronHint}`)}
            <Tooltip text={$_('editor.cronHint.tooltip')}>
              {#snippet children({ describedby })}
                <button type="button" class="cron-info" aria-describedby={describedby}
                  ><Icon name="info" size={13} label={$_('editor.cronHint.about')} /></button
                >
              {/snippet}
            </Tooltip>
            <a href={resolve('/settings')}>{$_('editor.cronHint.link')}</a>
          </p>
        {/if}
      </FormSection>

      <FormSection number="05" label={$_('eventImage.section')} hint={$_('eventImage.hint')}>
        {#if date}<EventImagePreview {image} />{/if}
        <div class="field">
          <Select options={imageStyles} bind:value={imageStyle} label={$_('eventImage.style')} />
        </div>
        <ToggleRow
          label={$_('eventImage.send')}
          sub={$_('eventImage.sendHint')}
          bind:checked={sendImage}
        />
        {#if imageError}<p class="image-error" role="status">{imageError}</p>{/if}
      </FormSection>

      <FormSection number="06" label={$_('editor.recording')} last={!eventId}>
        <ToggleRow
          label={$_('editor.autoUpload')}
          sub={$_('editor.autoUploadHint')}
          bind:checked={autoUpload}
        />
        {#if eventId && recordings.length}
          <List>
            {#each recordings as recording, index (recording.id)}
              <Row
                title={recording.fileName}
                meta={`${recording.source} · ${recording.mediaKind} · ${recording.filePath}`}
                detail={duration(recording.durationSeconds)}
                chevron={false}
                last={index === recordings.length - 1}
              >
                {#snippet control()}
                  <Button variant="quiet" compact onclick={() => (editing = recording)}>
                    {$_('video.open')}
                  </Button>
                {/snippet}
              </Row>
            {/each}
          </List>
        {/if}
      </FormSection>

      {#if eventId}
        <FormSection number="07" label={$_('editor.platform.label')} last>
          <List>
            {#each platforms as p, i (p.id)}
              {@const url = p.url}
              <Row
                title={p.label}
                meta={statusLabel(p.status)}
                detail={url ? $_('editor.platform.open') : undefined}
                chevron={!!url}
                onclick={url ? () => void openExternal(url) : undefined}
                last={i === platforms.length - 1}
              >
                {#snippet icon()}
                  <StatusDot
                    status={CONNECTOR_TONE[p.connector]}
                    label={$_(`editor.platform.connector.${p.connector}`)}
                    labelHidden
                  />
                {/snippet}
              </Row>
            {/each}
          </List>
          <p class="sync">
            <Badge tone={sync.tone} dot>{$_(`editor.platform.sync.${sync.key}`)}</Badge>
            {#if sync.detail}<small>{sync.detail}</small>{/if}
          </p>
        </FormSection>
      {/if}
    </aside>
  </form>

  <p class="note">{$_('editor.footNote')}</p>
  <StickyActionBar
    primary={eventId ? $_('editor.saveEdit') : $_('editor.saveNew')}
    secondary={$_('editor.cancel')}
    primaryDisabled={!canSave}
    onprimary={save}
    onsecondary={() => goto(resolve('/events'))}
    bottom="0"
  />
{/if}

{#if editing}
  <RecordingVideo
    recording={editing}
    title={autoTitle}
    titleEn={autoTitleEn}
    {description}
    onclose={() => (editing = null)}
    onsaved={(saved) => {
      recordings = recordings.map((r) => (r.id === saved.id ? saved : r));
      if (editing) editing = saved;
    }}
  />
{/if}

{#if behind.length}
  <Dialog
    open
    modalOnly
    title={$_('video.behind')}
    eyebrow={$_('video.title')}
    onclose={() => goto(resolve('/events'))}
  >
    <p class="ask">{$_('video.behindBody')}</p>
    {#snippet footer()}
      <Button disabled={updatingVideos} onclick={() => goto(resolve('/events'))}>
        {$_('video.behindNo')}
      </Button>
      <Button variant="primary" loading={updatingVideos} onclick={updateVideos}>
        {$_('video.behindYes')}
      </Button>
    {/snippet}
  </Dialog>
{/if}

<style>
  .pad {
    padding: 24px;
  }
  form {
    padding: 0 20px;
  }
  .slides {
    margin-top: 12px;
  }
  .english {
    display: flex;
    gap: 8px;
    align-items: center;
  }
  .english > :global(:first-child) {
    flex: 1;
    min-width: 0;
  }
  .two {
    display: grid;
    grid-template-columns: 1.35fr 1fr;
    gap: 8px;
  }
  .field {
    margin-bottom: 12px;
  }
  .cap {
    display: block;
    font-family: var(--font-mono);
    font-size: 9px;
    letter-spacing: 1.2px;
    text-transform: uppercase;
    color: var(--text-muted);
    margin-bottom: 6px;
  }
  small {
    display: block;
    font-family: var(--font-mono);
    font-size: 9px;
    color: var(--text-muted);
    letter-spacing: 1.2px;
    text-align: right;
    margin-top: 6px;
  }
  small.warn {
    color: var(--status-warn);
  }
  .sticky-preview {
    position: sticky;
    top: 0;
    z-index: 5;
    margin: 0 20px 20px;
  }
  .ask {
    margin: 0;
  }
  .image-error {
    margin: 8px 0 0;
    color: var(--status-warn);
    font-size: 12px;
    overflow-wrap: anywhere;
  }
  .note {
    padding: 24px 32px;
    text-align: center;
    color: var(--text-muted);
    font-family: var(--font-display);
    font-style: italic;
    font-size: 13px;
    line-height: 1.5;
  }
  .main-col,
  .publish-col {
    display: contents;
  }
  @media (min-width: 760px) {
    form {
      display: grid;
      grid-template-columns: minmax(340px, 1fr) minmax(280px, 380px);
      gap: 0 22px;
      padding-inline: 24px;
      align-items: start;
    }
    .main-col,
    .publish-col {
      display: block;
      min-width: 0;
    }
    .publish-col {
      position: sticky;
      top: calc(var(--preview-h, 0px) + 18px);
    }
    .note {
      max-width: 620px;
      margin: 0 auto;
    }
    .sticky-preview {
      margin: 0 0 20px;
      padding-inline: 24px;
    }
  }
  @media (min-width: 1360px) {
    form {
      grid-template-columns: minmax(560px, 1fr) 400px;
      gap: 0 32px;
      padding-inline: 32px;
    }
    .sticky-preview {
      padding-inline: 32px;
    }
  }
  .cron-hint {
    margin: 10px 0 0;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--text-muted);
  }
  .cron-info {
    display: inline-flex;
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
    cursor: help;
  }
</style>

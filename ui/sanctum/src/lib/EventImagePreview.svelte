<script lang="ts">
  /** The event's image as the core draws it, redrawn once typing pauses, with its downloads. */
  import { _ } from 'svelte-i18n';
  import { Button, Skeleton } from '@metocast/design-system';
  import { drawEventImage } from '@metocast/core-client';
  import type { EventImage } from '@metocast/core-client/schemas/event';
  import { notify } from '$lib/notifications.svelte';

  let { image }: { image: EventImage } = $props();

  const DOWNLOADS = [
    { key: 'jpeg', file: 'jpg', output: {} },
    { key: 'large', file: '8k.jpg', output: { width: 7680 } },
    { key: 'svg', file: 'svg', output: { format: 'svg' } },
  ] as const;

  let src = $state('');
  let failed = $state(false);
  let downloading = $state('');

  $effect(() => {
    const draft = { ...image };
    let stale = false;
    const timer = setTimeout(async () => {
      try {
        const blob = await drawEventImage(draft);
        if (stale) return;
        const previous = src;
        src = URL.createObjectURL(blob);
        failed = false;
        if (previous) URL.revokeObjectURL(previous);
      } catch {
        if (!stale) failed = true;
      }
    }, 400);
    return () => {
      stale = true;
      clearTimeout(timer);
    };
  });

  $effect(() => () => {
    if (src) URL.revokeObjectURL(src);
  });

  async function download({ key, file, output }: (typeof DOWNLOADS)[number]) {
    downloading = key;
    try {
      const url = URL.createObjectURL(await drawEventImage({ ...image }, output));
      const name = image.title.trim().replace(/[\\/:*?"<>|]+/g, ' ');
      Object.assign(document.createElement('a'), {
        href: url,
        download: `${image.dateTime.slice(0, 10)} ${name}.${file}`,
      }).click();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
    } catch (e) {
      notify({
        tier: 'error',
        kind: $_('eventImage.section'),
        source: 'Core',
        title: $_('eventImage.failed'),
        body: e instanceof Error ? e.message : String(e),
      });
    } finally {
      downloading = '';
    }
  }
</script>

{#if failed}
  <p role="status">{$_('eventImage.failed')}</p>
{:else if src}
  <img {src} alt={$_('eventImage.alt')} width="1280" height="720" />
{:else}
  <Skeleton height="200px" lines={1} />
{/if}
<div class="downloads" role="group" aria-label={$_('eventImage.download')}>
  {#each DOWNLOADS as choice (choice.key)}
    <Button variant="quiet" compact disabled={!!downloading} onclick={() => download(choice)}>
      ↓ {$_(`eventImage.sizes.${choice.key}`)}
    </Button>
  {/each}
</div>

<style>
  img {
    display: block;
    width: 100%;
    height: auto;
    border: 1px solid color-mix(in srgb, var(--text-primary) 14%, transparent);
  }
  p {
    margin: 0;
    color: var(--status-error);
  }
  .downloads {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    margin: 6px 0 12px;
  }
</style>

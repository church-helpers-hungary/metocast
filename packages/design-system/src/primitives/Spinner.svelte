<script lang="ts">
  interface Props {
    size?: number;
    /** Announced while the work is in progress. Required, so the wait is never silent. */
    label: string;
  }

  let { size = 20, label }: Props = $props();

  // The app icon's six petals, clockwise from the right. Literal colours, as in `FlameMark`:
  // they are the logo's artwork, not themeable roles.
  const petals = ['#FF4D5E', '#FF9F1C', '#FFD23F', '#3DDC84', '#22C3F0', '#8B5CF6'];

  /** Large enough to read as the logo: the petals breathe instead of chasing. */
  const SPLASH_FROM = 64;
  const splash = $derived(size >= SPLASH_FROM);
</script>

<span class="spinner" role="status" aria-live="polite" style:--sanctum-spinner-size={`${size}px`}>
  <svg
    viewBox="0 0 1024 1024"
    class:splash
    class:chase={!splash}
    aria-hidden="true"
    focusable="false"
  >
    <g class="turn">
      {#each petals as colour, i (colour)}
        <g transform={`rotate(${i * 60} 512 512)`}>
          <circle class="petal" style:--i={i} cx="662" cy="512" r="170" fill={colour} />
        </g>
      {/each}
    </g>
    <circle class="centre" cx="512" cy="512" r="64" fill="#FFFFFF" />
  </svg>
  <span class="visually-hidden">{label}</span>
</span>

<style>
  .spinner {
    display: inline-flex;
    width: var(--sanctum-spinner-size);
    height: var(--sanctum-spinner-size);
    flex-shrink: 0;
  }

  svg {
    width: 100%;
    height: 100%;
    isolation: isolate;
  }

  .petal {
    fill-opacity: 0.85;
    mix-blend-mode: screen;
  }

  /* Chase: light runs round the petals while the rose slowly turns. */
  .chase .turn {
    transform-origin: center;
    transform-box: view-box;
    animation: sanctum-turn calc(var(--motion-pulse) * 4) linear infinite;
  }

  .chase .petal {
    animation: sanctum-chase calc(var(--motion-pulse) * 2 / 3) linear infinite;
    animation-delay: calc(var(--motion-pulse) / 9 * (var(--i) - 5));
  }

  /* Splash: the petals fold into the centre and open again in a ripple, like a breath. */
  .splash .petal {
    transform-box: fill-box;
    transform-origin: center;
    animation: sanctum-bloom var(--motion-pulse) var(--motion-ease-standard) infinite;
    animation-delay: calc(var(--motion-pulse) / 22.5 * var(--i));
  }

  .splash .centre {
    transform-box: fill-box;
    transform-origin: center;
    animation: sanctum-breathe var(--motion-pulse) var(--motion-ease-standard) infinite;
  }

  @keyframes sanctum-turn {
    to {
      transform: rotate(360deg);
    }
  }

  @keyframes sanctum-chase {
    0% {
      fill-opacity: 0.95;
    }
    70%,
    100% {
      fill-opacity: 0.15;
    }
  }

  @keyframes sanctum-bloom {
    0%,
    100% {
      transform: translateX(-150px) scale(0.35);
    }
    50% {
      transform: none;
    }
  }

  @keyframes sanctum-breathe {
    0%,
    100% {
      transform: scale(1.5);
    }
    50% {
      transform: none;
    }
  }

  /*
   * Reduced motion stills the animation through the duration token: the rose stays drawn whole
   * and the status region keeps announcing, so the state is still indicated — it just does not move.
   */

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
    border: 0;
  }
</style>

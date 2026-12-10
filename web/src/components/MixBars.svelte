<script>
  /**
   * Hai thanh ngang xếp chồng: «Hiện tại» và «Em đề xuất», chia theo từ vựng, kanji, ngữ pháp.
   * Thanh đề xuất vào màn bằng tỉ lệ hiện tại rồi chuyển sang tỉ lệ đề xuất (máy bật «giảm chuyển động» thì đổi ngay).
   */
  import { onMount } from 'svelte';
  import { mixSegments, mixSpeech } from '../coach-state.js';

  let { current, proposed } = $props();

  const cur = $derived(mixSegments(current));
  const next = $derived(mixSegments(proposed));
  let animated = $state(false);

  onMount(() => {
    // Hai khung hình: lần vẽ đầu có tỉ lệ cũ, rồi mới đổi sang tỉ lệ đề xuất để có chuyển động.
    let r2 = 0;
    const r1 = requestAnimationFrame(() => {
      r2 = requestAnimationFrame(() => (animated = true));
    });
    return () => {
      cancelAnimationFrame(r1);
      cancelAnimationFrame(r2);
    };
  });

  const shown = $derived(animated ? next : cur);
</script>

<div class="mix">
  <p class="sr-only">Hiện tại: {mixSpeech(current)}. Em đề xuất: {mixSpeech(proposed)}.</p>
  <div class="line">
    <span class="tag">Hiện tại</span>
    <div class="bar" aria-hidden="true">
      {#each cur as s (s.key)}
        <span class="seg {s.key}" style="width: {s.pct}%">{#if s.pct >= 11}{Math.round(s.pct)}%{/if}</span>
      {/each}
    </div>
  </div>
  <div class="line">
    <span class="tag prop">Em đề xuất</span>
    <div class="bar" aria-hidden="true">
      {#each shown as s (s.key)}
        <span class="seg {s.key}" style="width: {s.pct}%">{#if s.pct >= 11}{Math.round(s.pct)}%{/if}</span>
      {/each}
    </div>
  </div>
  <ul class="legend" aria-hidden="true">
    {#each cur as s, i (s.key)}
      <li>
        <i class="sw {s.key}"></i>
        <span>{s.label}</span>
        <span class="muted">{Math.round(s.pct)}%{#if Math.round(next[i].pct) !== Math.round(s.pct)}{' → '}<strong>{Math.round(next[i].pct)}%</strong>{/if}</span>
      </li>
    {/each}
  </ul>
</div>

<style>
  .sr-only {
    position: absolute;
    width: 1px;
    height: 1px;
    margin: -1px;
    padding: 0;
    overflow: hidden;
    clip: rect(0 0 0 0);
    white-space: nowrap;
    border: 0;
  }
  .mix {
    --c-words: #058261;
    --c-kanji: #2c6fb3;
    --c-grammar: #c46a1c;
    display: grid;
    gap: 10px;
  }
  .line {
    display: grid;
    gap: 4px;
  }
  .tag {
    font-size: var(--fs-xs);
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--faint);
  }
  .tag.prop {
    color: var(--theme-ink);
  }
  .bar {
    display: flex;
    height: 34px;
    border-radius: 10px;
    overflow: hidden;
    background: var(--surface-2);
    gap: 2px;
  }
  .seg {
    display: grid;
    place-items: center;
    min-width: 0;
    overflow: hidden;
    color: #fff;
    font-size: var(--fs-xs);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    white-space: nowrap;
    transition: width 900ms var(--ease-out);
  }
  .seg.words {
    background: var(--c-words);
  }
  .seg.kanji {
    background: var(--c-kanji);
  }
  .seg.grammar {
    background: var(--c-grammar);
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 6px 16px;
    margin: 2px 0 0;
    padding: 0;
    list-style: none;
    font-size: var(--fs-sm);
  }
  .legend li {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .sw {
    width: 12px;
    height: 12px;
    border-radius: 4px;
  }
  .sw.words {
    background: var(--c-words);
  }
  .sw.kanji {
    background: var(--c-kanji);
  }
  .sw.grammar {
    background: var(--c-grammar);
  }
</style>

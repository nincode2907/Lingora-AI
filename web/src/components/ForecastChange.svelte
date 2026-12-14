<script>
  /**
   * Living Roadmap: thẻ «Lộ trình vừa được cập nhật» khi ngày dự kiến đạt mục tiêu đổi đáng kể so với
   * ảnh chụp dự báo trước (máy chủ so hai ảnh chụp cùng giả định, soạn câu không quy nguyên nhân).
   *
   * Props: change (`forecast_change` của máy chủ), compact (một câu cho màn Hôm nay).
   */
  import { forecastCard } from '../living-view.js';

  let { change, compact = false } = $props();
  const card = $derived(forecastCard(change));
</script>

{#if card}
  {#if compact}
    <p class="small living-line" class:good={card.tone === 'good'}>
      {card.line} <a href="#/roadmap">Xem lộ trình</a>
    </p>
  {:else}
    <section class="card living" class:good={card.tone === 'good'} aria-label={card.eyebrow}>
      <p class="eyebrow">Lingora Coach · {card.eyebrow}</p>
      <h2>{card.title}</h2>
      <div class="dates">
        <div>
          <span class="muted small">Dự báo trước đó</span>
          <s class="old">{card.previous}</s>
        </div>
        <span class="arrow" aria-hidden="true">→</span>
        <div>
          <span class="muted small">Dự báo mới</span>
          <strong class="new">{card.current}</strong>
        </div>
      </div>
      {#each card.notes as note (note)}<p class="small">{note}</p>{/each}
      <p class="muted small">{card.caveat}</p>
    </section>
  {/if}
{/if}

<style>
  .living h2 {
    margin: 2px 0 10px;
  }
  .living.good h2 {
    color: var(--theme-ink);
  }
  .dates {
    display: flex;
    align-items: flex-end;
    gap: 14px;
    flex-wrap: wrap;
    margin-bottom: 10px;
  }
  .dates div {
    display: grid;
    gap: 2px;
  }
  .old {
    color: var(--muted);
  }
  .new {
    font-size: var(--fs-xl);
  }
  .arrow {
    color: var(--faint);
    padding-bottom: 4px;
  }
  .living p {
    margin: 4px 0 0;
  }
  .living-line {
    margin: 0;
    padding: 10px 14px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    border: 1px solid var(--line);
    color: var(--text);
  }
  .living-line.good {
    background: var(--theme-soft);
    color: var(--theme-ink);
  }
</style>

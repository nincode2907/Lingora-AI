<script>
  /**
   * «Lingora Coach · Tổng kết tuần» (`GET /api/coach/weekly`): chỉ số tuần trước → tuần này (code tính), điều
   * làm tốt, điều cần chú ý, chiến lược tuần tới và kết quả của đề xuất trước. Lời của AI có nhãn «soạn».
   * Chưa có báo cáo thì hiện câu `needs` của máy chủ.
   */
  import brand from '../../../assets/brand/brand.json';
  import OriginBadge from './OriginBadge.svelte';
  import { metricView, VERDICT_LABELS } from '../growth-view.js';
  import { fullDay } from '../dash-view.js';

  let { weekly } = $props();
  const r = $derived(weekly?.report ?? null);
  const metrics = $derived((r?.metrics ?? []).map(metricView));
  const rev = $derived(r?.review_of_previous ?? null);
</script>

<section class="card" aria-labelledby="weekly-title">
  <div class="row between head">
    <h2 id="weekly-title">{brand.features.coach} · Tổng kết tuần</h2>
    {#if r}<span class="muted small">Tuần từ {fullDay(r.week_start)}</span>{/if}
  </div>

  {#if r}
    <p class="headline">{r.headline} <OriginBadge origin="ai" /></p>

    {#if metrics.length}
      <ul class="metrics">
        {#each metrics as m (m.key ?? m.label)}
          <li>
            <span class="ml">{m.label}</span>
            <span class="mv"><span class="prev">{m.prev}</span> <span class="ar" aria-hidden="true">→</span><span class="sr"> đến </span> <strong class="cur {m.tone}">{m.cur}</strong></span>
          </li>
        {/each}
      </ul>
    {/if}

    <div class="two">
      {#if r.wins?.length}
        <div>
          <h3>Điều sếp làm tốt</h3>
          <ul class="bul win">{#each r.wins as w, i (i)}<li>{w}</li>{/each}</ul>
        </div>
      {/if}
      {#if r.focus?.length}
        <div>
          <h3>Cần chú ý tuần tới</h3>
          <ul class="bul focus">{#each r.focus as f, i (i)}<li>{f}</li>{/each}</ul>
        </div>
      {/if}
    </div>

    {#if r.strategy}
      <div class="strategy">
        <h3>Chiến lược tuần tới</h3>
        <p>{r.strategy}</p>
      </div>
    {/if}

    {#if rev}
      <div class="review">
        <div class="row between">
          <h3>Đề xuất tuần trước: {rev.proposal_title}</h3>
          <span class="badge verdict {rev.verdict}">{VERDICT_LABELS[rev.verdict] ?? rev.verdict}</span>
        </div>
        <p>{rev.text}</p>
      </div>
    {/if}
  {:else}
    <p class="needs">{weekly?.needs ?? 'Chưa có tổng kết tuần.'}</p>
  {/if}
</section>

<style>
  .head {
    margin-bottom: 12px;
  }
  .head h2 {
    margin: 0;
  }
  .headline {
    margin: 0 0 14px;
    font-size: var(--fs-xl);
    font-weight: 700;
    line-height: 1.25;
    letter-spacing: -0.02em;
  }
  .metrics {
    list-style: none;
    margin: 0 0 16px;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(170px, 1fr));
    gap: 10px;
  }
  .metrics li {
    display: grid;
    gap: 2px;
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .ml {
    font-size: var(--fs-sm);
    color: var(--muted);
    font-weight: 600;
  }
  .mv {
    font-variant-numeric: tabular-nums;
    font-size: var(--fs-lg);
  }
  .prev {
    color: var(--muted);
  }
  .ar {
    color: var(--faint);
    margin: 0 2px;
  }
  .cur {
    font-weight: 750;
  }
  .cur.up {
    color: var(--theme-ink);
  }
  .cur.down {
    color: var(--warn);
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .two {
    display: grid;
    gap: 16px;
  }
  @media (min-width: 768px) {
    .two {
      grid-template-columns: 1fr 1fr;
      gap: 28px;
    }
  }
  h3 {
    margin: 0 0 6px;
    font-size: var(--fs-md);
  }
  .bul {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: 6px;
  }
  .bul li {
    position: relative;
    padding-left: 18px;
    line-height: 1.45;
  }
  .bul li::before {
    content: '';
    position: absolute;
    left: 2px;
    top: 0.6em;
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--theme);
  }
  .bul.focus li::before {
    background: var(--warn);
  }
  .strategy,
  .review {
    margin-top: 16px;
    padding: 14px 16px;
    border-radius: var(--radius-sm);
    background: var(--theme-soft);
  }
  .review {
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .strategy p,
  .review p {
    margin: 0;
    line-height: 1.5;
  }
  .verdict.worked {
    background: var(--theme-soft);
    color: var(--theme-ink);
  }
  .verdict.too_early {
    background: var(--surface-2);
    color: var(--muted);
  }
  .verdict.mixed,
  .verdict.no_effect {
    background: var(--warn-soft);
    color: var(--warn);
  }
  .needs {
    margin: 0;
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    color: var(--muted);
    line-height: 1.5;
  }
</style>

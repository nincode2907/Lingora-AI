<script>
  /**
   * «Nhận định của Lingora Coach» trên màn Tiến bộ: các nhận định mới nhất (kèm căn cứ là con số code tính),
   * hoặc lời nhắn hôm nay, hoặc câu «cần thêm dữ liệu» của máy chủ. Chỉ đọc kết quả đã lưu, không gọi AI.
   * Lời AI có nhãn «Lingora Coach soạn»; lời luật (source: rule) không gắn nhãn AI.
   */
  import brand from '../../../assets/brand/brand.json';
  import CoachOrb from './CoachOrb.svelte';
  import OriginBadge from './OriginBadge.svelte';
  import { INSIGHT_KIND_LABELS, shortDate, topInsights } from '../growth-view.js';

  let { mode, insights = null, brief = null, orb = 'idle' } = $props();
  const items = $derived(topInsights(insights, 3));
  const briefAi = $derived(brief?.source === 'ai');
</script>

<section class="card coach" aria-labelledby="coach-title">
  <div class="head">
    <CoachOrb state={orb} size={44} />
    <div class="grow">
      <h2 id="coach-title">Nhận định của {brand.features.coach}</h2>
      <p class="muted small">
        Em chỉ nói khi đã có số liệu làm căn cứ.{#if mode === 'insights'} Mỗi loại chỉ hiện nhận định đang áp dụng; bản cũ xem ở “Xem tất cả”.{/if}
      </p>
    </div>
    <a class="all small" href="#/coach">Xem tất cả</a>
  </div>

  {#if mode === 'insights'}
    <ul class="ins">
      {#each items as it, i (it.id)}
        <li style="--i: {i}">
          <div class="meta">
            <span class="kind {it.kind}">{INSIGHT_KIND_LABELS[it.kind] ?? 'Nhận định'}</span>
            <OriginBadge origin="ai" />
            {#if shortDate(it.created_at)}<span class="when muted small">từ {shortDate(it.created_at)}</span>{/if}
          </div>
          <p class="text">{it.text}</p>
          {#if it.evidence?.length}
            <p class="ev">
              {#each it.evidence as e (e.label)}<span class="evc"><span class="k">{e.label}</span> {e.value}</span>{/each}
            </p>
          {/if}
        </li>
      {/each}
    </ul>
  {:else if mode === 'brief'}
    <div class="one">
      {#if briefAi}<div class="meta"><OriginBadge origin="ai" /></div>{/if}
      <p class="text">{brief.message}</p>
      {#if brief.evidence?.length}
        <p class="ev">
          {#each brief.evidence as e (e.label)}<span class="evc"><span class="k">{e.label}</span> {e.value}</span>{/each}
        </p>
      {/if}
    </div>
  {:else}
    <p class="needs">{brief?.needs}</p>
  {/if}
</section>

<style>
  .coach {
    display: grid;
    gap: 14px;
  }
  .head {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .head h2 {
    margin: 0;
    font-size: var(--fs-lg);
  }
  .head p {
    margin: 0;
  }
  .all {
    flex: none;
    font-weight: 650;
    text-decoration: none;
    padding: 10px 4px;
  }
  .ins {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 12px;
  }
  @media (min-width: 900px) {
    .ins {
      grid-template-columns: repeat(auto-fit, minmax(240px, 1fr));
    }
  }
  .ins li,
  .one {
    display: grid;
    align-content: start;
    gap: 8px;
    padding: 14px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    border: 1px solid var(--line);
    animation: lg-rise var(--dur) var(--ease-out) backwards;
    animation-delay: calc(var(--i, 0) * 70ms);
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .kind {
    font-size: var(--fs-xs);
    font-weight: 750;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--theme-ink);
  }
  .kind.weakness {
    color: var(--warn);
  }
  .text {
    margin: 0;
    line-height: 1.5;
  }
  .ev {
    margin: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: flex-start;
    align-content: flex-start;
    gap: 6px;
  }
  .evc {
    padding: 2px 10px;
    border-radius: 999px;
    background: var(--card);
    border: 1px solid var(--line);
    font-size: var(--fs-xs);
    font-weight: 650;
  }
  .evc .k {
    font-weight: 500;
    color: var(--muted);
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

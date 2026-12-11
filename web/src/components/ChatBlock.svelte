<script>
  /**
   * Một khối hiển thị trong lời đáp của Coach. Dữ liệu do máy chủ tính sẵn từ kết quả công cụ; Coach
   * chỉ chọn khối nào được hiện. Bộ khối cố định: thẻ số liệu (metrics), bảng so sánh (table), biểu đồ
   * lịch ôn (chart, dùng lại LoadChart), thẻ kiến thức (items), lối sang bộ mô phỏng (simulator).
   * Khối lạ thì không dựng gì.
   */
  import LoadChart from './LoadChart.svelte';
  import { loadSeries } from '../forecast-view.js';
  import { itemBadge } from '../coach-chat.js';

  let { block } = $props();
  const data = $derived(block?.data ?? {});
  const fc = $derived(block?.kind === 'chart' ? data.forecast : null);
</script>

{#if block?.kind === 'metrics'}
  <section class="blk" aria-label={block.title}>
    <h4>{block.title}</h4>
    <dl class="tiles">
      {#each data.items ?? [] as it (it.label)}
        <div class="tile">
          <dt>{it.label}</dt>
          <dd>{it.value}</dd>
        </div>
      {/each}
    </dl>
  </section>
{:else if block?.kind === 'table'}
  <section class="blk" aria-label={block.title}>
    <h4>{block.title}</h4>
    <div class="scroll">
      <table>
        <thead>
          <tr>
            {#each data.columns ?? [] as c (c)}<th scope="col">{c}</th>{/each}
          </tr>
        </thead>
        <tbody>
          {#each data.rows ?? [] as row, i (i)}
            <tr class:hl={data.highlight === i}>
              {#each row as cell, j (j)}
                {#if j === 0}<th scope="row">{cell}</th>{:else}<td>{cell}</td>{/if}
              {/each}
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if data.note}<p class="note">{data.note}</p>{/if}
  </section>
{:else if block?.kind === 'chart' && fc}
  <section class="blk" aria-label={block.title}>
    <h4>{block.title}</h4>
    <LoadChart series={loadSeries(fc)} budget={fc.minutes_per_day} start={fc.start} />
  </section>
{:else if block?.kind === 'items'}
  <section class="blk" aria-label={block.title}>
    <h4>{block.title}</h4>
    <ul class="items">
      {#each data.items ?? [] as it (it.id)}
        <li>
          <svelte:element this={it.href ? 'a' : 'div'} class="item" href={it.href ?? undefined}>
            <span class="jp" lang="ja">{it.text}</span>
            <span class="body">
              {#if it.reading}<span class="reading" lang="ja">{it.reading}</span>{/if}
              {#if it.meaning}<span class="meaning">{it.meaning}</span>{/if}
              {#if it.note}<span class="inote">{it.note}</span>{/if}
            </span>
            <span class="badge">{itemBadge(it)}</span>
          </svelte:element>
        </li>
      {/each}
    </ul>
  </section>
{:else if block?.kind === 'simulator'}
  <a class="sim" href={data.href ?? '#/roadmap'}>
    <span>
      <strong>{block.title}</strong>
      <small>Bộ mô phỏng ở Lộ trình: đổi số phút và số từ mới để xem lượng tiếp cận và tải ôn.</small>
    </span>
    <span aria-hidden="true">→</span>
  </a>
{/if}

<style>
  .blk {
    display: grid;
    gap: 8px;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--card);
    min-width: 0;
  }
  h4 {
    margin: 0;
    font-size: var(--fs-xs);
    font-weight: 700;
    color: var(--muted);
    letter-spacing: 0.01em;
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(128px, 1fr));
    gap: 8px;
    margin: 0;
  }
  .tile {
    padding: 10px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    min-width: 0;
  }
  .tile dt {
    font-size: var(--fs-xs);
    color: var(--muted);
    line-height: 1.3;
  }
  .tile dd {
    margin: 4px 0 0;
    font-size: var(--fs-md);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
    overflow-wrap: anywhere;
  }
  .scroll {
    overflow-x: auto;
    -webkit-overflow-scrolling: touch;
  }
  table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--fs-xs);
    font-variant-numeric: tabular-nums;
  }
  th,
  td {
    padding: 7px 8px;
    text-align: left;
    border-bottom: 1px solid var(--line);
    white-space: nowrap;
  }
  thead th {
    color: var(--muted);
    font-weight: 650;
    white-space: normal;
    vertical-align: bottom;
  }
  tbody th {
    font-weight: 650;
  }
  tbody tr:last-child th,
  tbody tr:last-child td {
    border-bottom: 0;
  }
  tr.hl th,
  tr.hl td {
    background: var(--theme-soft);
  }
  .note {
    margin: 0;
    font-size: var(--fs-xs);
    color: var(--muted);
  }
  .items {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }
  .item {
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: 10px;
    min-height: 48px;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    color: var(--text);
    text-decoration: none;
  }
  a.item:focus-visible {
    outline: 2px solid var(--theme);
    outline-offset: 2px;
  }
  .jp {
    font-size: var(--fs-lg);
    font-weight: 650;
  }
  .body {
    display: grid;
    min-width: 0;
    font-size: var(--fs-xs);
    line-height: 1.35;
  }
  .reading {
    color: var(--muted);
  }
  .meaning {
    overflow-wrap: anywhere;
  }
  .inote {
    color: var(--muted);
  }
  .badge {
    font-size: 0.75rem;
    color: var(--theme-ink);
    background: var(--theme-soft);
    padding: 2px 8px;
    border-radius: 999px;
    white-space: nowrap;
  }
  .sim {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 48px;
    padding: 10px 12px;
    border: 1px dashed var(--line-strong);
    border-radius: var(--radius);
    color: var(--text);
    text-decoration: none;
  }
  .sim span:first-child {
    display: grid;
    gap: 2px;
  }
  .sim small {
    color: var(--muted);
    font-size: var(--fs-xs);
  }
  .sim:focus-visible {
    outline: 2px solid var(--theme);
    outline-offset: 2px;
  }
</style>

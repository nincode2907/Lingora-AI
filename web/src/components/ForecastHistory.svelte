<script>
  // Lịch sử dự báo (Living Roadmap, nhanxet 14/12/2026 mục 2.3): biểu đồ số ngày sớm hơn ngày đầu, chỉ
  // gồm các ngày cùng giả định. Đóng sẵn, không đặt ra mặc định: tránh biến việc học thành cuộc đua.
  import { onMount } from 'svelte';
  import { api } from '../api.js';
  import { historyChart } from '../living-view.js';

  let chart = $state(null);

  onMount(async () => {
    try {
      const r = await api.forecastHistory();
      chart = historyChart(r?.history);
    } catch {
      chart = null;
    }
  });
</script>

{#if chart}
  <details class="card fh">
    <summary>
      <span class="eyebrow">Hành trình đến mục tiêu</span>
      <span class="fh-title tone-{chart.tone}">{chart.title}</span>
    </summary>
    <p class="small fh-sum">{chart.summary}</p>
    <svg
      viewBox="0 0 {chart.width} {chart.height}"
      role="img"
      aria-label="Số ngày dự kiến sớm hơn theo từng ngày: {chart.summary}"
    >
      <line class="axis" x1={chart.left} x2={chart.right} y1={chart.zeroY} y2={chart.zeroY} />
      <text class="lab" x={chart.left - 6} y={chart.topY + 4} text-anchor="end">{chart.top}</text>
      <text class="lab" x={chart.left - 6} y={chart.bottomY + 4} text-anchor="end">{chart.bottom}</text>
      <path class="line" d={chart.path} />
      {#each chart.dots as d}
        <circle class="dot" cx={d.x} cy={d.y} r="3.5"><title>{d.label}</title></circle>
      {/each}
      <text class="lab" x={chart.left} y={chart.height - 6}>{chart.firstLabel}</text>
      <text class="lab" x={chart.right} y={chart.height - 6} text-anchor="end">{chart.lastLabel}</text>
    </svg>
    <p class="small fh-note">Trục dọc: số ngày dự kiến sớm hơn ngày đầu. {chart.caveat}</p>
  </details>
{/if}

<style>
  .fh summary {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 0.75rem;
    cursor: pointer;
    list-style: none;
  }
  .fh summary::-webkit-details-marker {
    display: none;
  }
  .fh summary::after {
    content: '▾';
    color: var(--faint);
  }
  .fh[open] summary::after {
    content: '▴';
  }
  .eyebrow {
    color: var(--muted);
    font-size: var(--fs-sm, 0.85rem);
  }
  .fh-title {
    margin-left: auto;
    font-weight: 600;
  }
  .tone-good {
    color: var(--theme-ink);
  }
  .fh-sum {
    margin: 0.6rem 0 0.4rem;
  }
  svg {
    width: 100%;
    height: auto;
    display: block;
  }
  .axis {
    stroke: var(--line);
    stroke-width: 1;
  }
  .line {
    fill: none;
    stroke: var(--theme-ink);
    stroke-width: 2;
    stroke-linejoin: round;
    stroke-linecap: round;
  }
  .dot {
    fill: var(--surface, #fff);
    stroke: var(--theme-ink);
    stroke-width: 2;
  }
  .lab {
    fill: var(--muted);
    font-size: 10px;
  }
  .fh-note {
    color: var(--muted);
    margin: 0.3rem 0 0;
  }
</style>

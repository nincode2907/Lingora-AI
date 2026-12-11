<script>
  /**
   * Biểu đồ đường: phút cần mỗi ngày trong 30 ngày tới. Một trục (phút), đường ngân sách nét đứt,
   * «lịch đã biết» là đường tham chiếu nét đứt màu trung tính, ba kịch bản mô phỏng là ba đường màu cố
   * định. Tên đường ghi ngay cuối đường (giãn ra khi sát nhau), có chú giải, rê chuột / chạm để xem số
   * từng ngày, và bảng số để đọc không cần màu.
   *
   * Props: series ([{ key, label, color, dashed, values }]), budget (phút), start (YYYY-MM-DD).
   */
  import { niceMax, ticks, dayLabel } from '../forecast-view.js';

  let { series = [], budget = 0, start = '' } = $props();

  const W = 360;
  const H = 210;
  const PAD = { l: 30, r: 92, t: 10, b: 24 };
  const iw = W - PAD.l - PAD.r;
  const ih = H - PAD.t - PAD.b;

  const n = $derived(Math.max(1, ...series.map((s) => s.values.length)));
  const max = $derived(niceMax(Math.max(budget * 1.1, ...series.flatMap((s) => s.values))));
  const x = (i) => PAD.l + (n <= 1 ? 0 : (i * iw) / (n - 1));
  const y = (v) => PAD.t + ih - (v / max) * ih;

  const paths = $derived(
    series.map((s) => ({
      ...s,
      d: s.values.map((v, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(v).toFixed(1)}`).join(''),
    })),
  );

  // Nhãn cuối đường: xếp theo độ cao, giãn ít nhất 12px để không chồng nhau.
  const endLabels = $derived.by(() => {
    const raw = series.map((s) => ({ key: s.key, label: s.short ?? s.label, color: s.color, y: y(s.values.at(-1) ?? 0) }));
    raw.sort((a, b) => a.y - b.y);
    for (let i = 1; i < raw.length; i++) raw[i].y = Math.max(raw[i].y, raw[i - 1].y + 12);
    const over = raw.length ? raw.at(-1).y - (PAD.t + ih) : 0;
    if (over > 0) for (const r of raw) r.y -= over;
    return raw;
  });

  let hover = $state(null);
  let svg = $state(null);

  function onMove(e) {
    if (!svg) return;
    const r = svg.getBoundingClientRect();
    const px = ((e.clientX - r.left) / r.width) * W;
    const i = Math.round(((px - PAD.l) / iw) * (n - 1));
    hover = i >= 0 && i < n ? i : null;
  }

  const tipLeft = $derived(hover === null ? 0 : (x(hover) / W) * 100);
</script>

<figure class="load-chart">
  <div class="plot">
    <svg
      bind:this={svg}
      viewBox="0 0 {W} {H}"
      role="img"
      aria-label="Phút cần mỗi ngày trong 30 ngày tới, ngân sách {budget} phút"
      onpointermove={onMove}
      onpointerdown={onMove}
      onpointerleave={() => (hover = null)}
    >
      {#each ticks(max) as t (t)}
        <line class="grid" x1={PAD.l} x2={PAD.l + iw} y1={y(t)} y2={y(t)} />
        <text class="axis" x={PAD.l - 6} y={y(t) + 4} text-anchor="end">{t}</text>
      {/each}
      {#each [0, 7, 14, 21, 29].filter((i) => i < n) as i (i)}
        <text class="axis" x={x(i)} y={H - 6} text-anchor="middle">{i === 0 ? 'Hôm nay' : dayLabel(start, i)}</text>
      {/each}
      {#if budget > 0}
        <line class="budget" x1={PAD.l} x2={PAD.l + iw} y1={y(budget)} y2={y(budget)} />
        <text class="budget-label" x={PAD.l + 4} y={y(budget) - 5}>Ngân sách {budget} phút</text>
      {/if}
      {#each paths as p (p.key)}
        <path d={p.d} fill="none" stroke={p.color} stroke-width="2" stroke-linejoin="round" stroke-linecap="round" stroke-dasharray={p.dashed ? '4 4' : null} />
      {/each}
      {#each endLabels as l (l.key)}
        <circle cx={PAD.l + iw + 6} cy={l.y} r="3" fill={l.color} />
        <text class="end" x={PAD.l + iw + 12} y={l.y + 4}>{l.label}</text>
      {/each}
      {#if hover !== null}
        <line class="cross" x1={x(hover)} x2={x(hover)} y1={PAD.t} y2={PAD.t + ih} />
        {#each series as s (s.key)}
          <circle cx={x(hover)} cy={y(s.values[hover] ?? 0)} r="4" fill={s.color} stroke="var(--card)" stroke-width="2" />
        {/each}
      {/if}
    </svg>
    {#if hover !== null}
      <div class="tip" style="left: {tipLeft}%" class:flip={tipLeft > 55} role="status">
        <strong>{hover === 0 ? 'Hôm nay' : dayLabel(start, hover)}</strong>
        {#each series as s (s.key)}
          <span class="tip-row"><i style="background: {s.color}"></i>{s.label}: {s.values[hover] ?? 0} phút</span>
        {/each}
      </div>
    {/if}
  </div>
  <ul class="legend">
    {#each series as s (s.key)}
      <li><i class:dashed={s.dashed} style="--c: {s.color}"></i>{s.label}</li>
    {/each}
    {#if budget > 0}<li><i class="dashed" style="--c: var(--muted)"></i>Ngân sách mỗi ngày</li>{/if}
  </ul>
  <details class="table-view">
    <summary class="small">Xem bảng số</summary>
    <div class="scroll">
      <table class="small">
        <thead>
          <tr><th>Ngày</th>{#each series as s (s.key)}<th>{s.label}</th>{/each}</tr>
        </thead>
        <tbody>
          {#each Array.from({ length: n }, (_, i) => i) as i (i)}
            <tr><td>{i === 0 ? 'Hôm nay' : dayLabel(start, i)}</td>{#each series as s (s.key)}<td>{s.values[i] ?? 0}</td>{/each}</tr>
          {/each}
        </tbody>
      </table>
    </div>
  </details>
</figure>

<style>
  .load-chart {
    margin: 0;
    display: grid;
    gap: 8px;
  }
  .plot {
    position: relative;
  }
  svg {
    width: 100%;
    height: auto;
    display: block;
    touch-action: pan-y;
  }
  .grid {
    stroke: var(--line);
    stroke-width: 1;
  }
  .axis {
    fill: var(--faint);
    font-size: 10px;
  }
  .budget {
    stroke: var(--muted);
    stroke-width: 1.5;
    stroke-dasharray: 2 3;
  }
  .budget-label {
    fill: var(--muted);
    font-size: 10px;
  }
  .end {
    fill: var(--text);
    font-size: 10.5px;
  }
  .cross {
    stroke: var(--line-strong);
    stroke-width: 1;
  }
  .tip {
    position: absolute;
    top: 0;
    transform: translateX(8px);
    display: grid;
    gap: 2px;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--card);
    box-shadow: var(--shadow);
    font-size: var(--fs-xs);
    pointer-events: none;
    white-space: nowrap;
    z-index: 2;
  }
  .tip.flip {
    transform: translateX(calc(-100% - 8px));
  }
  .tip-row {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .tip-row i {
    width: 8px;
    height: 8px;
    border-radius: 50%;
  }
  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 14px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-size: var(--fs-xs);
    color: var(--muted);
  }
  .legend li {
    display: inline-flex;
    align-items: center;
    gap: 6px;
  }
  .legend i {
    width: 16px;
    height: 0;
    border-top: 2px solid var(--c);
  }
  .legend i.dashed {
    border-top-style: dashed;
  }
  .table-view summary {
    cursor: pointer;
    color: var(--muted);
    min-height: 32px;
    display: flex;
    align-items: center;
  }
  .scroll {
    max-height: 240px;
    overflow: auto;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th,
  td {
    padding: 4px 6px;
    text-align: right;
    border-bottom: 1px solid var(--line);
  }
  th:first-child,
  td:first-child {
    text-align: left;
  }
</style>

<script>
  /**
   * «Những ngày sếp đã cố gắng»: lịch hoạt động kiểu GitHub. Bốn mức theo số câu hoặc số phút (chưa học, nhẹ, vừa,
   * nhiều) và một dấu riêng cho ngày nghỉ của tuần (chuỗi và thành tựu vẫn giữ; không tô đỏ ngày không học).
   * Bấm một ngày thì xem điều sếp đã học và ôn hôm đó (`GET /api/progress/day/{ngày}`). Khoảng 30 / 90 / 365 ngày;
   * nút dài hơn chỉ hiện khi lịch sử đủ dài. Ô hiện lần lượt theo cột khi cuộn tới lần đầu.
   */
  import { onMount } from 'svelte';
  import { api } from '../api.js';
  import { fullDay } from '../dash-view.js';
  import { ACTIVITY_LABELS, cellAria, dayLines, heatGrid, heatSpan, heatStats, lastDays, visibleRanges } from '../growth-view.js';

  let { rhythm, today } = $props();

  let range = $state(30);
  let selected = $state('');
  let detail = $state(null);
  let loading = $state(false);
  let detailError = $state('');
  let seen = $state(false);
  let root;
  let scroller = $state(null);
  const cache = new Map();

  const ranges = $derived(visibleRanges(rhythm.first_day, today));
  const grid = $derived(heatGrid(lastDays(rhythm.heatmap, heatSpan(range, rhythm.first_day, today))));
  const flat = $derived(grid.columns.flatMap((col, ci) => col.map((c, ri) => ({ c, ci, ri }))));
  const stats = $derived(heatStats(rhythm));
  const lines = $derived(dayLines(detail));
  const WEEKDAYS = ['Thứ Hai', 'Thứ Ba', 'Thứ Tư', 'Thứ Năm', 'Thứ Sáu', 'Thứ Bảy', 'Chủ nhật'];
  const selectedCell = $derived(selected ? (rhythm.heatmap.find((c) => c.day === selected) ?? null) : null);

  function weekdayName(day) {
    const [y, m, d] = day.split('-').map(Number);
    return WEEKDAYS[(new Date(Date.UTC(y, m - 1, d)).getUTCDay() + 6) % 7];
  }

  onMount(() => {
    if (typeof IntersectionObserver !== 'function') {
      seen = true;
      return;
    }
    const io = new IntersectionObserver(
      (es) => {
        if (es.some((e) => e.isIntersecting)) {
          seen = true;
          io.disconnect();
        }
      },
      { threshold: 0.15 },
    );
    io.observe(root);
    return () => io.disconnect();
  });

  // Khoảng dài thì cuộn tới ngày mới nhất (bên phải).
  $effect(() => {
    void range;
    if (scroller) scroller.scrollLeft = scroller.scrollWidth;
  });

  async function pick(day) {
    if (selected === day) {
      selected = '';
      detail = null;
      return;
    }
    selected = day;
    detailError = '';
    if (cache.has(day)) {
      detail = cache.get(day);
      return;
    }
    detail = null;
    loading = true;
    try {
      const d = await api.progressDay(day);
      cache.set(day, d);
      if (selected === day) detail = d;
    } catch (e) {
      if (selected === day) detailError = e.message;
    } finally {
      if (selected === day) loading = false;
    }
  }
</script>

<section class="card" bind:this={root} aria-labelledby="heat-title">
  <div class="row between head">
    <h2 id="heat-title">Những ngày sếp đã cố gắng</h2>
    {#if ranges.length > 1}
      <div class="rg" role="radiogroup" aria-label="Khoảng ngày">
        {#each ranges as r (r.value)}
          <button type="button" role="radio" aria-checked={r.value === range} class:on={r.value === range} onclick={() => (range = r.value)}>{r.label}</button>
        {/each}
      </div>
    {/if}
  </div>

  <ul class="stats3">
    {#each stats as s (s.key)}
      <li>
        <span class="lab">{s.label}</span>
        <strong>{s.value}</strong>
        <span class="sub">{s.sub}</span>
      </li>
    {/each}
  </ul>

  <div class="hm" class:side={range === 30}>
  <div class="left">
  <div class="scroll" bind:this={scroller}>
    <div class="map" class:in={seen} data-range={range} style="--cols: {grid.columns.length}">
      <div class="months" aria-hidden="true">
        {#each grid.months as m (m.col)}<span style="grid-column: {m.col + 1}">{m.label}</span>{/each}
      </div>
      <div class="body">
        <div class="wd" aria-hidden="true"><span>T2</span><span></span><span>T4</span><span></span><span>T6</span><span></span><span>CN</span></div>
        <div class="cells" role="grid" aria-label="Lịch hoạt động {range} ngày">
          {#each flat as { c, ci, ri } (`${ci}-${ri}`)}
            {#if c}
              <button
                type="button"
                class="cell l{c.activity}"
                class:rest={c.rest}
                class:today={c.day === today}
                class:sel={c.day === selected}
                style="--d: {Math.min(ci * 16, 640)}ms"
                aria-label={cellAria(c)}
                aria-pressed={c.day === selected}
                title={cellAria(c)}
                onclick={() => pick(c.day)}
              ></button>
            {:else}
              <span class="cell blank"></span>
            {/if}
          {/each}
        </div>
      </div>
    </div>
  </div>

  <ul class="legend" aria-label="Chú giải">
    <li class="muted small">Ít</li>
    {#each ACTIVITY_LABELS as label, i (i)}<li><span class="sw l{i}"></span><span class="sr">{label}</span></li>{/each}
    <li class="muted small">Nhiều</li>
    <li class="restkey small muted"><span class="sw rest"></span>Ngày nghỉ của tuần, chuỗi vẫn giữ</li>
  </ul>
  </div>

  <div class="right">
  {#if selected}
    <div class="detail" role="region" aria-live="polite" aria-label="Chi tiết ngày {fullDay(selected)}">
      <div class="dh">
        <div>
          <strong>{weekdayName(selected)}, {fullDay(selected)}</strong>
          {#if selectedCell}<span class="lv">{selectedCell.rest ? 'Ngày nghỉ' : ACTIVITY_LABELS[selectedCell.activity]}</span>{/if}
        </div>
        <button type="button" class="x" aria-label="Đóng chi tiết" onclick={() => pick(selected)}>×</button>
      </div>
      {#if loading}
        <div class="skeleton sk-block" style="height: 72px"></div>
      {:else if detailError}
        <p class="error">{detailError}</p>
      {:else}
        <dl class="dl">
          {#each lines as l (l.key)}
            <div class="line">
              <dt>{l.title}</dt>
              <dd>
                {l.text}
                {#if l.items?.length}
                  <span class="items">
                    {#each l.items as it (it.item_id)}<span class="it ja" class:missed={it.missed} title={it.missed ? 'Có lượt trả lời sai' : ''}>{it.text}</span>{/each}
                  </span>
                {/if}
              </dd>
            </div>
          {/each}
        </dl>
      {/if}
    </div>
  {:else}
    <p class="hint small faint">Bấm vào một ô để xem hôm đó sếp đã học gì.</p>
  {/if}
  </div>
  </div>
</section>

<style>
  .head {
    margin-bottom: 12px;
    flex-wrap: wrap;
    gap: 8px 12px;
  }
  .head h2 {
    margin: 0;
  }
  .rg {
    display: inline-flex;
    padding: 3px;
    gap: 2px;
    border-radius: 999px;
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .rg button {
    min-height: 36px;
    padding: 0 14px;
    border: 0;
    border-radius: 999px;
    background: none;
    color: var(--muted);
    font: inherit;
    font-size: var(--fs-sm);
    font-weight: 650;
    cursor: pointer;
  }
  .rg button.on {
    background: var(--card);
    color: var(--theme-ink);
    box-shadow: var(--shadow-sm);
  }

  .stats3 {
    list-style: none;
    margin: 0 0 16px;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
  }
  .stats3 li {
    display: grid;
    gap: 1px;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .stats3 .lab {
    font-size: var(--fs-xs);
    font-weight: 650;
    color: var(--muted);
  }
  .stats3 strong {
    font-size: var(--fs-2xl);
    line-height: 1.1;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
  }
  .stats3 .sub {
    font-size: var(--fs-xs);
    color: var(--faint);
    line-height: 1.25;
  }

  .scroll {
    overflow-x: auto;
    padding: 4px 2px 8px;
  }
  .map {
    --cell: 30px;
    --gap: 5px;
    width: max-content;
    margin: 0 auto;
  }
  @media (min-width: 768px) {
    .map {
      --cell: 40px;
      --gap: 6px;
    }
  }
  .map[data-range='90'] {
    --cell: 22px;
    --gap: 4px;
  }
  .map[data-range='365'] {
    --cell: 15px;
    --gap: 3px;
    margin: 0;
  }
  .months {
    display: grid;
    grid-template-columns: repeat(var(--cols), var(--cell));
    column-gap: var(--gap);
    margin-left: 34px;
    height: 20px;
    font-size: var(--fs-xs);
    color: var(--faint);
    white-space: nowrap;
  }
  .body {
    display: flex;
    gap: 6px;
  }
  .wd {
    display: grid;
    grid-template-rows: repeat(7, var(--cell));
    row-gap: var(--gap);
    width: 28px;
    font-size: var(--fs-xs);
    line-height: var(--cell);
    color: var(--faint);
  }
  .cells {
    display: grid;
    grid-auto-flow: column;
    grid-template-rows: repeat(7, var(--cell));
    grid-auto-columns: var(--cell);
    gap: var(--gap);
  }
  .cell {
    position: relative;
    padding: 0;
    border: 1px solid transparent;
    border-radius: max(3px, calc(var(--cell) * 0.24));
    background: var(--surface-2);
    cursor: pointer;
    touch-action: manipulation;
    opacity: 0;
  }
  .cell.blank {
    background: none;
    cursor: default;
  }
  .in .cell {
    animation: cell-in 0.4s var(--ease-out) var(--d, 0ms) both;
  }
  .in .cell.blank {
    animation: none;
  }
  @keyframes cell-in {
    from {
      opacity: 0;
      transform: scale(0.5);
    }
    to {
      opacity: 1;
      transform: scale(1);
    }
  }
  /* Bốn mức: cùng một dải xanh của thương hiệu, đậm dần. */
  .l0 {
    background: var(--surface-2);
    border-color: var(--line);
  }
  .l1 {
    background: #bfe9d8;
  }
  .l2 {
    background: #54c79c;
  }
  .l3 {
    background: var(--theme);
  }
  .cell.today {
    outline: 2px solid var(--text);
    outline-offset: 1px;
  }
  .cell.sel {
    outline: 2px solid var(--accent);
    outline-offset: 2px;
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--accent) 25%, transparent);
  }
  .cell:focus-visible {
    outline: 2px solid var(--theme);
    outline-offset: 2px;
  }
  /* Ngày nghỉ của tuần: chấm riêng, không phải một mức. */
  .cell.rest::after {
    content: '';
    position: absolute;
    inset: 22%;
    border-radius: 50%;
    border: 2px dashed var(--theme);
    opacity: 0.8;
  }
  .map[data-range='365'] .cell.rest::after {
    border-width: 1.5px;
    inset: 18%;
  }

  .legend {
    list-style: none;
    margin: 6px 0 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 6px;
  }
  .legend li {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .sw {
    position: relative;
    display: inline-block;
    width: 16px;
    height: 16px;
    border-radius: 4px;
    border: 1px solid transparent;
  }
  .sw.l0 {
    border-color: var(--line);
  }
  .sw.rest {
    background: var(--card);
    border: 2px dashed var(--theme);
    border-radius: 50%;
    opacity: 1;
    width: 16px;
    height: 16px;
  }
  .restkey {
    margin-left: 14px;
  }
  .sr {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
  }
  .hint {
    margin: 10px 0 0;
  }
  /* Khoảng 30 ngày chỉ có vài cột: trên màn rộng, chi tiết ngày nằm bên phải lưới. */
  @media (min-width: 900px) {
    .hm.side {
      display: grid;
      grid-template-columns: auto minmax(0, 1fr);
      gap: 0 32px;
      align-items: start;
    }
    .hm.side .hint {
      margin-top: 40px;
    }
    .hm.side .detail {
      margin-top: 4px;
    }
    .hm.side .map {
      margin: 0;
    }
  }

  .detail {
    margin-top: 14px;
    padding: 14px 16px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    border: 1px solid var(--line);
    animation: lg-rise var(--dur) var(--ease-out) backwards;
  }
  .dh {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
    margin-bottom: 8px;
  }
  .dh strong {
    margin-right: 8px;
  }
  .lv {
    padding: 2px 10px;
    border-radius: 999px;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-size: var(--fs-xs);
    font-weight: 700;
  }
  .x {
    flex: none;
    width: 40px;
    height: 40px;
    margin: -8px -8px 0 0;
    border: 0;
    border-radius: 50%;
    background: none;
    color: var(--muted);
    font-size: 1.5rem;
    line-height: 1;
    cursor: pointer;
  }
  .dl {
    margin: 0;
    display: grid;
    gap: 8px;
  }
  .line {
    display: grid;
    grid-template-columns: 110px minmax(0, 1fr);
    gap: 10px;
  }
  .line dt {
    font-size: var(--fs-sm);
    font-weight: 650;
    color: var(--muted);
  }
  .line dd {
    margin: 0;
    line-height: 1.45;
  }
  .items {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 6px;
  }
  .it {
    padding: 1px 10px;
    border-radius: 8px;
    background: var(--card);
    border: 1px solid var(--line);
  }
  .it.missed {
    border-color: color-mix(in srgb, var(--warn) 45%, #fff);
    background: var(--warn-soft);
  }
  @media (max-width: 480px) {
    .line {
      grid-template-columns: 1fr;
      gap: 0;
    }
    .stats3 strong {
      font-size: var(--fs-xl);
    }
  }
  @media (prefers-reduced-motion: reduce) {
    .cell {
      opacity: 1;
    }
    .in .cell {
      animation: none;
    }
  }
</style>

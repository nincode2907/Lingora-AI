<script>
  /**
   * Tiến bộ: ba kỳ Hôm nay / 7 ngày / 30 ngày (số mục «vững»), so với hôm qua, biểu đồ «vững» theo
   * ngày, lịch ô màu kèm chuỗi và độ đều đặn, tuần so với tuần trước, thời gian học, bằng chứng
   * tiến bộ hằng tuần và nhật ký hành trình. Không điểm, cấp hay bảng xếp hạng.
   */
  import { onMount } from 'svelte';
  import { api, peek } from '../api.js';
  import { weeks, regularityText, cellTitle, cellClass, LEVEL_LABELS, LEGEND } from '../calendar.js';
  import { highlight, evidenceLine } from '../evidence.js';
  import { barRatios, shortDay } from '../dash-view.js';

  // Có số cũ trong bộ nhớ thì hiện ngay, không phát lại hiệu ứng vào màn.
  const cached = peek('/progress');
  const rv = cached ? '' : 'reveal';

  let data = $state(cached ?? null);
  let evidence = $state(peek('/progress/evidence') ?? null);
  let error = $state('');
  let tab = $state('today');

  onMount(async () => {
    try {
      data = await api.progress();
    } catch (e) {
      error = e.message;
    }
    try {
      evidence = await api.evidence();
    } catch {
      // Bằng chứng tiến bộ không bắt buộc cho màn hình này.
    }
  });

  const tabs = $derived(data?.progress.tabs ?? []);
  const tabIndex = $derived(Math.max(0, tabs.findIndex((t) => t.key === tab)));
  const period = $derived(tabs[tabIndex]);
  const rows = $derived(data ? weeks(data.rhythm.calendar) : []);
  const dailyMinutes = $derived(data ? data.rhythm.calendar.filter((d) => d.minutes > 0).slice(-14).reverse() : []);
  const bars = $derived(data ? barRatios(data.progress.timeline) : []);
  const peak = $derived(Math.max(0, ...bars.map((b) => b.solid)));
  const maxMinutes = $derived(Math.max(1, ...dailyMinutes.map((d) => d.minutes)));

  function diff(a, b) {
    if (b === null || b === undefined) return '';
    const d = a - b;
    return d === 0 ? 'bằng tuần trước' : d > 0 ? `+${d} phút so với tuần trước` : `${d} phút so với tuần trước`;
  }
</script>

<header class="page-head">
  <div>
    <h1>Tiến bộ</h1>
    <p>Mục vững, nhịp học và những mốc bạn đã đi qua.</p>
  </div>
  {#if tabs.length}
    <div class="seg" role="tablist" aria-label="Kỳ xem số liệu" style="--n: {tabs.length}; --idx: {tabIndex}">
      {#each tabs as t (t.key)}
        <button type="button" role="tab" aria-selected={tab === t.key} class:on={tab === t.key} onclick={() => (tab = t.key)}>{t.label}</button>
      {/each}
    </div>
  {/if}
</header>

{#if error}<p class="error">{error}</p>{/if}

{#if !data && !error}
  <!-- Khung chờ đúng hình nội dung: ba ô số, biểu đồ, lịch. -->
  <div class="stack-lg" aria-busy="true" aria-label="Đang tải">
    <div class="card raised">
      <div class="hero-stats">
        {#each [0, 1, 2] as n (n)}<div class="skeleton sk-tile"></div>{/each}
      </div>
      <div class="skeleton sk-line" style="width: 70%"></div>
    </div>
    <div class="layout-main-side">
      <div class="stack-lg">
        <div class="skeleton sk-block" style="height: 230px"></div>
        <div class="skeleton sk-block" style="height: 320px"></div>
      </div>
      <div class="stack-lg">
        <div class="skeleton sk-block" style="height: 150px"></div>
        <div class="skeleton sk-block" style="height: 190px"></div>
      </div>
    </div>
  </div>
{:else if data}
  <div class="stack-lg">
    <!-- Số liệu của kỳ đang chọn. -->
    <section class="card raised hero {rv}">
      {#if period}
        {#key period.key}
          <div class="hero-stats swap">
            <div class="stat">
              <strong class="accent">{data.progress.solid_now}</strong>
              <span>vững hiện có</span>
            </div>
            <div class="stat">
              <strong>+{period.solid_gained}</strong>
              <span>thành vững</span>
            </div>
            <div class="stat">
              <strong>{period.minutes}</strong>
              <span>phút học</span>
            </div>
          </div>
          <div class="chips-line">
            <span class="badge">{period.new_items} mục mới</span>
            <span class="badge">{period.answers} lượt trả lời</span>
            <span class="badge">{period.days_studied} ngày có học</span>
            {#if period.recall_percent !== null}<span class="badge ok">nhớ {period.recall_percent}% khi ôn lại</span>{/if}
            {#if period.reading_percent !== null}<span class="badge ok">đọc hiểu đúng {period.reading_percent}%</span>{/if}
          </div>
        {/key}
      {/if}
      <p class="vs small muted">{data.progress.vs_yesterday.text}</p>
    </section>

    <div class="layout-main-side">
      <div class="stack-lg">
        <section class="card {rv}" style="--i: 1">
          <div class="row between head-row">
            <h2>Mục «vững» theo ngày</h2>
            <span class="muted small">{bars.length} ngày gần nhất</span>
          </div>
          {#if bars.length}
            <div class="chart">
              <div class="bars" role="img" aria-label="Số mục vững tích luỹ theo ngày, cao nhất {peak}">
                {#each bars as b, i (b.day)}
                  <div class="col" title="{shortDay(b.day)}: {b.solid} mục vững">
                    <span class="bar" class:last={i === bars.length - 1} style="--r: {b.ratio}; --k: {i}"></span>
                  </div>
                {/each}
              </div>
              {#if peak === 0}
                <p class="chart-hint muted small">Chưa có mục nào thành vững. Cột sẽ cao lên khi bạn ôn đều.</p>
              {/if}
            </div>
            <div class="axis small faint">
              <span>{shortDay(bars[0].day)}</span>
              {#if bars.length > 6}<span>{shortDay(bars[Math.floor(bars.length / 2)].day)}</span>{/if}
              <span>{shortDay(bars[bars.length - 1].day)}</span>
            </div>
          {:else}
            <p class="muted">Chưa có dữ liệu.</p>
          {/if}
        </section>

        <section class="card {rv}" style="--i: 2">
          <div class="row between head-row">
            <h2>Lịch học</h2>
          </div>
          <div class="stats two">
            <div class="stat">
              <strong>{data.rhythm.streak.current}</strong>
              <span>chuỗi ngày học · tốt nhất {data.rhythm.streak.best}</span>
            </div>
            <div class="stat">
              <strong>{regularityText(data.rhythm)}</strong>
              <span>độ đều đặn</span>
            </div>
          </div>
          <div class="cal-wrap">
            <div class="cal" role="grid" aria-label="Lịch ô màu">
              <div class="head" aria-hidden="true">
                {#each ['T2', 'T3', 'T4', 'T5', 'T6', 'T7', 'CN'] as d (d)}<span>{d}</span>{/each}
              </div>
              {#each rows as row, i (i)}
                <div class="week" role="row">
                  {#each row as c, j (j)}
                    {#if c}
                      <span class="cell {cellClass(c)}" class:counted={c.counted} role="gridcell" title={cellTitle(c)} aria-label={cellTitle(c)}>{c.day.slice(-2)}</span>
                    {:else}
                      <span class="cell blank"></span>
                    {/if}
                  {/each}
                </div>
              {/each}
            </div>
            <ul class="legend">
              {#each LEGEND as l (l.key)}
                <li><span class="swatch {l.key}"></span>{l.label}</li>
              {/each}
            </ul>
          </div>
          <details class="how">
            <summary>Cách tính</summary>
            <p class="muted small">{data.rhythm.rule}</p>
          </details>
        </section>
      </div>

      <div class="stack-lg">
        <section class="card {rv}" style="--i: 2">
          <h2>Tuần so với tuần trước</h2>
          {#if data.progress.weeks.length >= 2}
            <div class="table-wrap">
              <table>
                <thead>
                  <tr><th>Tuần từ</th><th class="num">Phút</th><th class="num">Ngày</th><th class="num">Mới</th><th class="num">Vững</th></tr>
                </thead>
                <tbody>
                  {#each data.progress.weeks as w (w.from)}
                    <tr>
                      <td>{shortDay(w.from)}</td>
                      <td class="num">{w.minutes}</td>
                      <td class="num">{w.days_studied}</td>
                      <td class="num">{w.new_items}</td>
                      <td class="num">{w.solid_gained}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
            {#if diff(data.progress.weeks[0].minutes, data.progress.weeks[1].minutes)}
              <p class="vs-week"><span class="badge ok">{diff(data.progress.weeks[0].minutes, data.progress.weeks[1].minutes)}</span></p>
            {/if}
          {:else}
            <p class="muted small">Số so sánh hiện từ tuần thứ hai.</p>
          {/if}
        </section>

        <section class="card {rv}" style="--i: 3">
          <div class="row between head-row">
            <h2>Thời gian học</h2>
            <span class="muted small">{data.progress.sessions} buổi 5 phút</span>
          </div>
          <p class="total"><span class="num-xl">{data.progress.total_minutes}</span> <span class="muted">phút tích luỹ</span></p>
          {#if dailyMinutes.length}
            <ul class="mins">
              {#each dailyMinutes as d (d.day)}
                <li>
                  <span class="d">{shortDay(d.day)}</span>
                  <span class="progress" style="--p: {d.minutes / maxMinutes}"></span>
                  <span class="m">{d.minutes}′</span>
                  <span class="badge lvl">{LEVEL_LABELS[d.level] ?? d.level}</span>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="muted small">Chưa có ngày nào ghi thời gian.</p>
          {/if}
        </section>

        <section class="card {rv}" style="--i: 4">
          <h2>Bằng chứng tiến bộ tuần này</h2>
          {#if !evidence}
            <p class="muted small">Chưa lấy được.</p>
          {:else if evidence.status === 'ready' && evidence.passage}
            <p class="ja passage">
              {#each highlight(evidence.passage.body, evidence.items) as part, i (i)}{#if part.mark}<mark>{part.text}</mark>{:else}{part.text}{/if}{/each}
            </p>
            {#if evidence.passage.translation_vi}<p class="muted small">{evidence.passage.translation_vi}</p>{/if}
            <p class="faint small">{evidence.note}</p>
          {:else if evidence.status === 'pending'}
            <p class="muted small">Lingora Coach đang soạn đoạn đọc ở nền. Quay lại sau.</p>
          {:else}
            <p class="muted small">{evidence.note}</p>
          {/if}
          {#if evidence?.item_evidence?.length}
            <ul class="evidence small">
              {#each evidence.item_evidence as e (e.item_id)}
                <li><span class="ja"><strong>{e.text}</strong></span> <span class="muted">{evidenceLine(e)}</span></li>
              {/each}
            </ul>
          {:else if evidence?.items?.length}
            <p class="muted small ja">Mục: {evidence.items.join('、')}</p>
          {/if}
        </section>

        <section class="card {rv}" style="--i: 5">
          <div class="row between head-row">
            <h2>Nhật ký hành trình</h2>
            <a class="small link-a" href="#/roadmap">Xem lộ trình</a>
          </div>
          {#if data.journey.length}
            <ol class="tl">
              {#each data.journey as j (j.at + j.title)}
                <li>
                  <span class="muted small">{j.at.slice(0, 10).split('-').reverse().join('/')}</span>
                  <strong>{j.title}</strong>
                  <span class="muted small">{j.detail}</span>
                </li>
              {/each}
            </ol>
          {:else}
            <p class="muted small">Chưa có mốc nào. Thành tựu đầu tiên sẽ hiện ở đây kèm ngày.</p>
          {/if}
        </section>
      </div>
    </div>
  </div>
{/if}

<style>
  /* Ô lưới không co hẹp hơn nội dung (bảng rộng): bảng tự cuộn ngang trong .table-wrap. */
  .stack-lg > :global(*),
  .stack > :global(*) {
    min-width: 0;
  }

  /* Bộ chọn kỳ: nút phân đoạn, có thanh trượt báo kỳ đang chọn. */
  .seg {
    position: relative;
    display: grid;
    grid-template-columns: repeat(var(--n), 1fr);
    padding: 3px;
    border-radius: 14px;
    background: color-mix(in srgb, var(--line) 80%, #fff);
    min-width: min(100%, 300px);
  }
  .seg::before {
    content: '';
    position: absolute;
    top: 3px;
    bottom: 3px;
    left: 3px;
    width: calc((100% - 6px) / var(--n));
    border-radius: 11px;
    background: var(--card);
    box-shadow: var(--shadow-sm);
    transform: translateX(calc(var(--idx) * 100%));
    transition: transform var(--dur) var(--ease-out);
  }
  .seg button {
    position: relative;
    min-height: 40px;
    padding: 0 12px;
    border: 0;
    border-radius: 11px;
    background: none;
    font: inherit;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--muted);
    cursor: pointer;
    transition: color var(--dur-fast);
  }
  .seg button.on {
    color: var(--theme-ink);
  }
  @media (max-width: 560px) {
    .seg {
      width: 100%;
    }
    .page-head {
      gap: 14px;
    }
  }

  .hero {
    padding-bottom: 16px;
  }
  .hero-stats {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 10px;
  }
  .hero-stats .stat {
    padding: 12px 14px;
    gap: 4px;
  }
  .hero-stats .stat strong {
    font-size: var(--fs-2xl);
  }
  .hero-stats .stat strong.accent {
    color: var(--theme);
  }
  .hero-stats .stat span {
    line-height: 1.3;
  }
  .sk-tile {
    height: 92px;
    border-radius: var(--radius-sm);
  }
  .swap {
    animation: lg-fade var(--dur) var(--ease) backwards;
  }
  .chips-line {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 12px;
  }
  .vs {
    margin: 12px 0 0;
  }
  @media (min-width: 768px) {
    .hero-stats .stat strong {
      font-size: var(--fs-3xl);
    }
  }

  .head-row {
    margin-bottom: 12px;
  }
  .head-row h2 {
    margin: 0;
  }

  /* Biểu đồ cột: mỗi cột là một ngày; chiều cao chạy bằng scaleY. */
  .chart {
    position: relative;
  }
  .bars {
    display: flex;
    align-items: stretch;
    gap: 3px;
    height: 150px;
    border-bottom: 1px solid var(--line-strong);
  }
  .col {
    position: relative;
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: flex-end;
  }
  /* Vạch nền mảnh cho ngày không có cột. */
  .col::before {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: 0;
    height: 3px;
    border-radius: 2px;
    background: color-mix(in srgb, var(--line-strong) 70%, #fff);
  }
  .bar {
    position: relative;
    display: block;
    width: 100%;
    height: 100%;
    border-radius: 4px 4px 2px 2px;
    background: linear-gradient(180deg, color-mix(in srgb, var(--theme) 60%, var(--accent)), var(--theme));
    transform-origin: bottom;
    transform: scaleY(var(--r));
    transition: transform var(--dur-slow) var(--ease-out);
    animation: bar-grow var(--dur-slow) var(--ease-out) backwards;
    animation-delay: calc(var(--k) * 12ms);
  }
  @keyframes bar-grow {
    from {
      transform: scaleY(0);
    }
  }
  .bar.last {
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 45%, transparent);
  }
  .chart-hint {
    position: absolute;
    inset: 0 0 12px;
    display: grid;
    place-items: center;
    margin: 0;
    padding: 0 16px;
    text-align: center;
  }
  .axis {
    display: flex;
    justify-content: space-between;
    margin-top: 6px;
  }

  /* Lịch ô màu: ô vuông, lưới gọn bên trái, chú thích bên phải (dưới lưới trên điện thoại). */
  .stats.two {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    margin-bottom: 16px;
  }
  .stats.two .stat strong {
    font-size: var(--fs-xl);
    white-space: nowrap;
  }
  @media (min-width: 768px) {
    .stats.two .stat strong {
      font-size: var(--fs-2xl);
    }
  }
  .cal-wrap {
    display: flex;
    flex-wrap: wrap;
    gap: 16px 28px;
    align-items: flex-start;
  }
  .cal {
    display: grid;
    gap: 5px;
    flex: 1 1 280px;
    max-width: 380px;
  }
  .head,
  .week {
    display: grid;
    grid-template-columns: repeat(7, minmax(0, 1fr));
    gap: 5px;
    text-align: center;
  }
  .head {
    font-size: var(--fs-xs);
    font-weight: 600;
    color: var(--faint);
  }
  .cell {
    display: grid;
    place-items: center;
    aspect-ratio: 1;
    max-height: 48px;
    border-radius: 9px;
    font-size: var(--fs-xs);
    font-variant-numeric: tabular-nums;
    border: 1px solid var(--line);
  }
  .cell.blank {
    border: 0;
  }
  .cell.none {
    background: var(--surface-2);
    color: var(--faint);
  }
  .cell.rhythm,
  .swatch.rhythm {
    background: #d6f1e8;
    border-color: transparent;
  }
  .cell.studied,
  .swatch.studied {
    background: #8fd9bd;
    border-color: transparent;
  }
  .cell.goal,
  .swatch.goal {
    background: var(--theme);
    border-color: transparent;
    color: #fff;
  }
  .cell.extra,
  .swatch.extra {
    background: #04604a;
    border-color: transparent;
    color: #fff;
  }
  .swatch.none {
    background: var(--surface-2);
  }
  .cell.rest,
  .swatch.rest {
    background: var(--card);
    border: 2px dashed var(--theme);
  }
  .cell.missed,
  .swatch.missed {
    background: #f5e7e6;
    border-color: transparent;
    color: #8a4b4b;
  }
  .cell.before,
  .swatch.before {
    background: transparent;
    border-style: dotted;
    color: var(--faint);
    opacity: 0.7;
  }
  .legend {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px 14px;
    font-size: var(--fs-xs);
    color: var(--muted);
    flex: 1 1 150px;
  }
  .legend li {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  @media (min-width: 640px) {
    .legend {
      flex-direction: column;
      flex-wrap: nowrap;
      gap: 8px;
      padding-top: 24px;
    }
  }
  .swatch {
    flex: none;
    width: 14px;
    height: 14px;
    border-radius: 4px;
    border: 1px solid var(--line);
  }
  .how {
    margin-top: 14px;
  }
  .how summary {
    cursor: pointer;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--muted);
    min-height: 32px;
  }
  .how p {
    margin: 6px 0 0;
  }

  /* Tuần so với tuần trước, thời gian học. */
  .vs-week {
    margin: 10px 0 0;
  }
  .total {
    display: flex;
    align-items: baseline;
    gap: 8px;
    margin-bottom: 12px;
  }
  .mins {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .mins li {
    display: grid;
    grid-template-columns: 44px 1fr 42px auto;
    align-items: center;
    gap: 10px;
    font-size: var(--fs-sm);
  }
  .mins .d {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .mins .m {
    text-align: right;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .mins .lvl {
    min-width: 84px;
    justify-content: center;
  }

  /* Bằng chứng. */
  .passage {
    font-size: var(--fs-lg);
    line-height: 1.8;
  }
  mark {
    background: color-mix(in srgb, var(--accent) 30%, #fff);
    border-radius: 4px;
    padding: 0 2px;
  }
  .evidence {
    list-style: none;
    margin: 10px 0 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }

  /* Nhật ký: trục dọc, mỗi mốc một chấm. */
  .link-a {
    font-weight: 600;
    text-decoration: none;
  }
  .tl {
    list-style: none;
    margin: 0;
    padding: 0 0 0 26px;
    display: grid;
    gap: 16px;
    position: relative;
  }
  .tl::before {
    content: '';
    position: absolute;
    left: 5px;
    top: 8px;
    bottom: 8px;
    width: 2px;
    border-radius: 2px;
    background: var(--line);
  }
  .tl li {
    position: relative;
    display: grid;
    gap: 1px;
  }
  .tl li::before {
    content: '';
    position: absolute;
    left: -26px;
    top: 5px;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: var(--card);
    border: 3px solid var(--theme);
  }
</style>

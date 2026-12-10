<script>
  /**
   * Tiến bộ: ba thẻ Hôm nay / 7 ngày / 30 ngày (số mục «vững»), so với hôm qua, tiến bộ tuần,
   * lịch ô màu, độ đều đặn, chuỗi ngày học, thành tựu và nhật ký hành trình, thời gian học từng
   * ngày và tổng tích luỹ, bằng chứng tiến bộ hằng tuần. Không điểm, cấp hay bảng xếp hạng.
   */
  import { onMount } from 'svelte';
  import { api } from '../api.js';
  import { weeks, regularityText, cellTitle, cellClass, LEVEL_LABELS, LEGEND } from '../calendar.js';
  import { highlight, evidenceLine } from '../evidence.js';

  let data = $state(null);
  let evidence = $state(null);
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

  const period = $derived(data?.progress.tabs.find((t) => t.key === tab) ?? data?.progress.tabs[0]);
  const rows = $derived(data ? weeks(data.rhythm.calendar) : []);
  const dailyMinutes = $derived(data ? data.rhythm.calendar.filter((d) => d.minutes > 0).slice(-14).reverse() : []);

  function diff(a, b) {
    if (b === null || b === undefined) return '';
    const d = a - b;
    return d === 0 ? '(bằng tuần trước)' : d > 0 ? `(+${d} so với tuần trước)` : `(${d} so với tuần trước)`;
  }
</script>

<h1>Tiến bộ</h1>

{#if error}<p class="error">{error}</p>{/if}

{#if !data && !error}
  <p class="muted">Đang tải…</p>
{:else if data}
  <!-- Laptop: hai cột, thẻ tổng quan trải ngang trên cùng. -->
  <div class="cols">
    <section class="card span">
      <div class="tabs" role="tablist">
        {#each data.progress.tabs as t (t.key)}
          <button
            type="button"
            role="tab"
            aria-selected={tab === t.key}
            class:on={tab === t.key}
            onclick={() => (tab = t.key)}>{t.label}</button
          >
        {/each}
      </div>
      {#if period}
        <div class="stats">
          <div><strong>{data.progress.solid_now}</strong><span class="muted small">mục «vững» hiện có</span></div>
          <div><strong>+{period.solid_gained}</strong><span class="muted small">thành vững</span></div>
          <div><strong>{period.minutes}</strong><span class="muted small">phút</span></div>
        </div>
        <p class="muted small">
          {period.new_items} mục mới · {period.answers} lượt trả lời · {period.days_studied} ngày có học
          {#if period.recall_percent !== null}· nhớ được {period.recall_percent}% khi ôn lại{/if}
          {#if period.reading_percent !== null}· đọc hiểu đúng {period.reading_percent}%{/if}
        </p>
      {/if}
      <p>{data.progress.vs_yesterday.text}</p>
    </section>

    <section class="card">
      <h2>Mục «vững» theo ngày</h2>
      {#if data.progress.timeline.length}
        <ul class="timeline">
          {#each data.progress.timeline.slice(-8) as p (p.day)}
            <li><span class="muted small">{p.day.slice(5)}</span> <strong>{p.solid}</strong></li>
          {/each}
        </ul>
      {:else}
        <p class="muted">Chưa có dữ liệu.</p>
      {/if}
    </section>

    <section class="card">
      <h2>Tuần so với tuần trước</h2>
      {#if data.progress.weeks.length >= 2}
        <div class="table-wrap">
          <table>
            <thead>
              <tr><th>Tuần từ</th><th class="num">Phút</th><th class="num">Ngày học</th><th class="num">Mục mới</th><th class="num">Thành vững</th></tr>
            </thead>
            <tbody>
              {#each data.progress.weeks as w (w.from)}
                <tr>
                  <td>{w.from.slice(5)}</td>
                  <td class="num">{w.minutes}</td>
                  <td class="num">{w.days_studied}</td>
                  <td class="num">{w.new_items}</td>
                  <td class="num">{w.solid_gained}</td>
                </tr>
              {/each}
            </tbody>
          </table>
        </div>
        <p class="muted small">
          Tuần này: {data.progress.weeks[0].minutes} phút {diff(data.progress.weeks[0].minutes, data.progress.weeks[1].minutes)}
        </p>
      {:else}
        <p class="muted">Cần ít nhất hai tuần dữ liệu để so sánh. Số thật hiện từ tuần thứ hai.</p>
      {/if}
    </section>

    <section class="card">
      <h2>Lịch học</h2>
      <p>
        Chuỗi ngày học: <strong>{data.rhythm.streak.current}</strong> (tốt nhất {data.rhythm.streak.best}) · Độ đều đặn:
        <strong>{regularityText(data.rhythm)}</strong>
      </p>
      <p class="muted small">{data.rhythm.rule}</p>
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
      <ul class="legend small">
        {#each LEGEND as l (l.key)}
          <li><span class="swatch {l.key}"></span>{l.label}</li>
        {/each}
      </ul>
    </section>

    <section class="card">
      <h2>Thời gian học</h2>
      <p>Tổng tích luỹ: <strong>{data.progress.total_minutes} phút</strong> · {data.progress.sessions} buổi 5 phút</p>
      {#if dailyMinutes.length}
        <div class="table-wrap">
          <table>
            <thead><tr><th>Ngày</th><th>Mức</th><th class="num">Phút</th></tr></thead>
            <tbody>
              {#each dailyMinutes as d (d.day)}
                <tr><td>{d.day}</td><td>{LEVEL_LABELS[d.level] ?? d.level}</td><td class="num">{d.minutes}</td></tr>
              {/each}
            </tbody>
          </table>
        </div>
      {:else}
        <p class="muted">Chưa có ngày nào ghi thời gian.</p>
      {/if}
    </section>

    <section class="card">
      <h2>Bằng chứng tiến bộ tuần này</h2>
      {#if !evidence}
        <p class="muted">Chưa lấy được.</p>
      {:else if evidence.status === 'ready' && evidence.passage}
        <p class="muted small">{evidence.note}</p>
        <p class="ja passage">
          {#each highlight(evidence.passage.body, evidence.items) as part, i (i)}{#if part.mark}<mark>{part.text}</mark>{:else}{part.text}{/if}{/each}
        </p>
        {#if evidence.passage.translation_vi}<p class="muted small">{evidence.passage.translation_vi}</p>{/if}
      {:else if evidence.status === 'pending'}
        <p class="muted">Lingora Coach đang soạn đoạn đọc (chạy ở nền). Quay lại sau.</p>
      {:else}
        <p class="muted">{evidence.note}</p>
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

    <section class="card">
      <h2>Nhật ký hành trình</h2>
      {#if data.journey.length}
        <ul class="journey">
          {#each data.journey as j (j.at + j.title)}
            <li>
              <span class="muted small">{j.at.slice(0, 10)}</span>
              <strong>{j.title}</strong>
              <span class="muted small">{j.detail}</span>
            </li>
          {/each}
        </ul>
      {:else}
        <p class="muted">Chưa có mốc nào. Thành tựu đầu tiên sẽ hiện ở đây kèm ngày.</p>
      {/if}
    </section>
  </div>

  <p><a class="btn block" href="#/roadmap">Xem lộ trình</a></p>
{/if}

<style>
  .card {
    margin-bottom: 12px;
  }
  .tabs {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 6px;
    margin-bottom: 10px;
  }
  .tabs button {
    min-height: 44px;
    border: 1px solid var(--line);
    background: var(--card);
    border-radius: 10px;
    font: inherit;
    font-weight: 600;
    color: var(--text);
    cursor: pointer;
    transition:
      background-color var(--dur-fast),
      border-color var(--dur-fast),
      transform var(--dur-fast) var(--ease);
  }
  .tabs button:active {
    transform: scale(0.97);
  }
  @media (hover: hover) {
    .tabs button:not(.on):hover {
      border-color: var(--theme);
    }
  }
  .tabs button.on {
    background: var(--theme);
    border-color: var(--theme);
    color: #fff;
  }
  .stats {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    gap: 8px;
    text-align: center;
  }
  .stats strong {
    display: block;
    font-size: 1.5rem;
    color: var(--theme);
  }
  .timeline {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    gap: 10px;
    flex-wrap: wrap;
  }
  .cal {
    display: grid;
    gap: 4px;
  }
  .head,
  .week {
    display: grid;
    grid-template-columns: repeat(7, 1fr);
    gap: 4px;
    text-align: center;
  }
  .head {
    font-size: 0.75rem;
    color: var(--muted);
  }
  .cell {
    display: block;
    min-height: 34px;
    line-height: 34px;
    border-radius: 8px;
    font-size: 0.8rem;
    text-align: center;
    border: 1px solid var(--line);
  }
  .cell.blank {
    border: 0;
  }
  .cell.none {
    background: var(--card);
    color: var(--muted);
  }
  .cell.rhythm,
  .swatch.rhythm {
    background: #cdeee3;
  }
  .cell.studied,
  .swatch.studied {
    background: #8fd9bd;
  }
  .cell.goal,
  .swatch.goal {
    background: var(--theme);
    color: #fff;
  }
  .cell.extra,
  .swatch.extra {
    background: #04604a;
    color: #fff;
  }
  .swatch.none {
    background: var(--card);
  }
  .cell.rest,
  .swatch.rest {
    background: var(--card);
    border: 2px dashed var(--theme);
  }
  .cell.missed,
  .swatch.missed {
    background: #f1e4e4;
    color: #8a4b4b;
  }
  .cell.before,
  .swatch.before {
    background: transparent;
    border-style: dotted;
    color: var(--muted);
    opacity: 0.6;
  }
  .evidence {
    list-style: none;
    margin: 8px 0 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }
  mark {
    background: #cdeee3;
    border-radius: 3px;
    padding: 0 1px;
  }
  .legend {
    list-style: none;
    margin: 8px 0 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
  }
  .swatch {
    display: inline-block;
    width: 12px;
    height: 12px;
    border-radius: 3px;
    border: 1px solid var(--line);
    margin-right: 4px;
    vertical-align: middle;
  }
  .passage {
    font-size: 1.1rem;
    line-height: 1.7;
  }
  .journey {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .journey li {
    display: grid;
  }
</style>

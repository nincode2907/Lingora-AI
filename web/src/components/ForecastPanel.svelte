<script>
  /**
   * Lộ trình có con số (đợt 3): bốn chỉ số tách nhau, dự báo lịch ôn 30 ngày (lịch đã biết và ba kịch
   * bản mô phỏng), ba phương án nhịp học kèm lời so sánh của Lingora Coach (mọi con số do bộ mô phỏng
   * tính), và mô phỏng tích lũy sếp tự chỉnh. Chọn một phương án là bước sếp duyệt: đổi số phút mỗi
   * ngày của mục tiêu, có bản lộ trình mới.
   *
   * Props: onchanged() gọi sau khi sếp đổi số phút (màn Lộ trình tải lại).
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import OriginBadge from './OriginBadge.svelte';
  import LoadChart from './LoadChart.svelte';
  import Segmented from './Segmented.svelte';
  import {
    loadSeries,
    checkpointRows,
    plusOneText,
    kindsLine,
    minutesText,
    adviceFor,
    num,
    plusOneRows,
    signed,
    splitText,
    SIGNAL_LABELS,
    CONFIDENCE_TIERS,
    loadVerdict,
    loadNumbers,
  } from '../forecast-view.js';

  // `parts`: phần cần hiện (màn Lộ trình chia ba tab, màn Tiến bộ chỉ cần bốn chỉ số):
  // 'metrics' bốn chỉ số, 'load' tải ôn 30 ngày, 'options' ba phương án, 'sim' mô phỏng tích lũy.
  let { onchanged = () => {}, parts = ['metrics', 'load', 'options', 'sim'] } = $props();
  const has = (k) => parts.includes(k);

  let data = $state(null);
  let error = $state('');
  let sim = $state(null);
  let simBusy = $state(false);
  let applying = $state(0);
  // Tham số mô phỏng sếp chỉnh (null: theo lộ trình).
  let simMinutes = $state(null);
  let simWords = $state(null);
  let simDays = $state(null);

  async function load() {
    error = '';
    try {
      data = await api.roadmapForecast();
      sim = data.simulation ?? null;
    } catch (e) {
      error = e.message;
    }
  }
  onMount(load);

  const fc = $derived(data?.forecast ?? null);
  const series = $derived(loadSeries(fc));
  const advice = $derived(data?.advice ?? null);
  const options = $derived(data?.options ?? []);
  const rows = $derived(checkpointRows(sim?.base));
  const plusRows = $derived(plusOneRows(sim));
  const baseInput = $derived(sim?.base?.input ?? null);
  const normal = $derived(fc?.scenarios?.find((s) => s.key === 'normal') ?? null);
  const goalMinutes = $derived(fc?.minutes_per_day ?? null);
  // Số phút đang thử khác mục tiêu: hành động tiếp theo là đổi số phút (sếp duyệt).
  const simOther = $derived(baseInput && goalMinutes != null && baseInput.minutes !== goalMinutes ? baseInput.minutes : null);

  let timer = null;
  function resimulate() {
    clearTimeout(timer);
    timer = setTimeout(async () => {
      simBusy = true;
      try {
        sim = (await api.roadmapSimulate({ minutes: simMinutes, words: simWords, days: simDays })).simulation;
      } catch (e) {
        error = e.message;
      } finally {
        simBusy = false;
      }
    }, 300);
  }

  function setNum(kind, raw, lo, hi) {
    const v = Number.parseInt(raw, 10);
    if (!Number.isFinite(v)) return;
    const c = Math.min(hi, Math.max(lo, v));
    if (kind === 'minutes') simMinutes = c;
    else simWords = c;
    resimulate();
  }

  async function choose(o) {
    if (!confirm(`Đổi nhịp học thành ${o.minutes} phút mỗi ngày? Lộ trình sẽ được tính lại từ hôm nay.`)) return;
    applying = o.minutes;
    error = '';
    try {
      await api.applyPace(o.minutes);
      simMinutes = null;
      simWords = null;
      simDays = null;
      await load();
      onchanged();
    } catch (e) {
      error = e.message;
    } finally {
      applying = 0;
    }
  }

  const DAY_OPTIONS = [3, 4, 5, 6, 7].map((d) => ({ value: d, label: String(d), sub: 'ngày' }));
</script>

{#if error}<p class="error small">{error}</p>{/if}

{#if data && !fc}
  <!-- Chưa có mục tiêu: màn Lộ trình đã mời đặt mục tiêu. -->
{:else if !data}
  <section class="card fp-skeleton" aria-busy="true" aria-label="Đang tính dự báo">
    <p class="muted small">Đang tính dự báo lịch ôn…</p>
  </section>
{:else}
  {#if has('metrics')}
  <!-- Bốn chỉ số: học hết phạm vi không đồng nghĩa với nhớ, dùng được hay đỗ kỳ thi. -->
  <section class="card" aria-labelledby="fp-metrics">
    <h2 id="fp-metrics">Bốn chỉ số khác nhau</h2>
    <ul class="metrics">
      {#each data.metrics.items as m (m.key)}
        <li class="metric" class:none={m.percent == null}>
          <span class="m-label">{m.label}</span>
          <strong class="m-val">{m.value ?? (m.percent == null ? 'Chưa đánh giá' : `${m.percent}%`)}</strong>
          <span class="small">{m.detail}</span>
          {#if m.early}<span class="badge early small">{m.early}</span>{/if}
          <span class="muted small">{m.scope}</span>
        </li>
      {/each}
    </ul>
  </section>
  {/if}

  {#if has('load')}
  <!-- Dự báo lịch ôn: lịch đã biết khác lịch mô phỏng. -->
  <section class="card" aria-labelledby="fp-load">
    <div class="head-row">
      <h2 id="fp-load">Phút cần mỗi ngày, 30 ngày tới</h2>
      {#if data.signal}<span class="badge {data.signal.key}">{SIGNAL_LABELS[data.signal.key] ?? ''}</span>{/if}
    </div>
    {#if loadVerdict(fc)}<p class="verdict-line"><strong>{loadVerdict(fc)}</strong></p>{/if}
    <LoadChart {series} budget={fc.minutes_per_day} start={fc.start} />
    <p class="muted small">
      “Lịch đã biết” chỉ đếm thẻ đang có ngày hẹn. Ba đường còn lại chạy tiếp lịch ôn FSRS của từng thẻ, cộng
      {kindsLine(fc.new_per_day[0], fc.new_per_day[1], fc.new_per_day[2])} mới mỗi ngày học và các lượt ôn phát sinh
      sau đó, nên cao hơn. Mỗi ngày chỉ làm trong ngân sách; phần không kịp thành thẻ tồn, dồn sang ngày sau. Tỉ lệ nhớ {Math.round(fc.recall.rate * 100)}%{fc.recall.observed
        ? ` theo ${num(fc.recall.answers)} lượt ôn 30 ngày gần nhất`
        : ' (mức đích của FSRS, chưa đủ lượt ôn của sếp)'}; học {fc.days_per_week} ngày mỗi tuần.
    </p>
    {#if normal}
      {@const n3 = loadNumbers(normal)}
      <!-- Ba con số tách bạch (nhanxet 7.2): học được bao nhiêu, cần bao nhiêu, còn dồn lại bao nhiêu. -->
      <dl class="load3" aria-label="Kịch bản thông thường">
        <div><dt>Phút học được mỗi ngày</dt><dd>{n3.done} phút</dd></div>
        <div><dt>Phút cần để ôn hết</dt><dd>{n3.need} phút</dd></div>
        <div><dt>Thẻ tồn cuối 30 ngày</dt><dd>{num(n3.backlog)} thẻ</dd></div>
      </dl>
      <p class="muted small">Theo kịch bản thông thường; {normal.over_budget_days} ngày cần quá ngân sách.</p>
    {/if}
    {#if data.signal}<p class="small">{SIGNAL_LABELS[data.signal.key]}: {data.signal.reason}.</p>{/if}
    {#if fc.confidence}
      <div class="conf" aria-label="Độ tin cậy của dự báo">
        <p class="small"><strong>Độ tin cậy của dự báo:</strong> {fc.confidence.label}. {fc.confidence.detail}</p>
        <ol class="tiers">
          {#each CONFIDENCE_TIERS as t (t.level)}
            <li class:on={t.level === fc.confidence.level} aria-current={t.level === fc.confidence.level ? 'step' : undefined}>
              <strong class="small">{t.label}</strong>
              <span class="muted small">{t.text}</span>
            </li>
          {/each}
        </ol>
        <p class="faint small">Đây là phân loại theo lượng dữ liệu, không phải tỉ lệ chính xác của dự báo.</p>
      </div>
    {/if}
  </section>
  {/if}

  {#if has('options')}
  <!-- Ba phương án và lời so sánh của Coach. -->
  <section class="card" aria-labelledby="fp-options">
    <h2 id="fp-options">Ba phương án nhịp học</h2>
    {#if advice}
      <div class="advice" class:ai={advice.source === 'ai'}>
        <div class="adv-head">
          <strong class="small">{brand.features.coach}</strong>
          {#if advice.source === 'ai'}
            <OriginBadge origin="ai" />
          {:else}
            <span class="muted small">App soạn từ số liệu bên dưới</span>
          {/if}
        </div>
        <p>{advice.summary}</p>
        {#if advice.reason}<p class="small">{advice.reason}</p>{/if}
        {#if advice.source === 'ai'}<p class="faint small">Số liệu tính ngày {advice.as_of}; mọi con số do app tính, Coach chỉ so sánh.</p>{/if}
        {#if advice.stale}<p class="notice small">Số liệu hôm nay đã khác lúc Coach so sánh. Lời trên giữ đúng số của ngày {advice.as_of}; các thẻ phương án bên dưới là số hôm nay.</p>{/if}
      </div>
    {/if}
    <ul class="opts">
      {#each options as o (o.key)}
        <li class="opt" class:current={o.current} class:rec={advice?.recommend === o.key}>
          <div class="opt-head">
            <strong class="num-lg">{o.minutes} <small>phút/ngày</small></strong>
            {#if o.current}<span class="badge">Hiện tại</span>{/if}
            {#if advice?.recommend === o.key}<span class="badge theme">Coach khuyên</span>{/if}
          </div>
          <p class="small opt-label">{o.label}</p>
          <dl>
            <dt>Nhịp trung bình mỗi ngày học</dt><dd>{kindsLine(o.words_per_day, o.grammar_per_day, o.kanji_per_day)}</dd>
            <dt>Tháng đầu</dt><dd>{splitText(o)}</dd>
            <dt>Sau một năm</dt><dd>{kindsLine(o.words_year, o.grammar_year, o.kanji_year)}</dd>
            <dt>Phút cần, tháng 3</dt><dd>{minutesText(o.minutes_month3)}</dd>
            <dt>Phút cần, tháng 12</dt><dd>{minutesText(o.minutes_month12)} (ngày nhiều nhất {minutesText(o.peak_minutes)})</dd>
            <dt>Ngày vượt ngân sách</dt><dd>{o.over_budget_days} ngày trong năm</dd>
            <dt>Thẻ tồn nhiều nhất</dt><dd>{num(o.max_backlog)} thẻ</dd>
          </dl>
          {#if adviceFor(advice, o.key)}<p class="small tradeoff">{adviceFor(advice, o.key)}</p>{/if}
          {#if !o.current}
            <button class="btn sm" disabled={applying !== 0} onclick={() => choose(o)}>
              {applying === o.minutes ? 'Đang đổi…' : `Chọn ${o.minutes} phút mỗi ngày`}
            </button>
          {/if}
        </li>
      {/each}
    </ul>
    <p class="faint small">
      Nhịp ở đây là trung bình dài hạn của bộ mô phỏng; “Kế hoạch ngày học tới” ở mục Bài kế tiếp tính theo lịch ôn thật hôm nay nên có thể khác vài mục.
      Số mục là lượng tiếp cận (đã học lần đầu), không phải lượng đã thuộc. Ngày học hết phạm vi kiến thức không phải
      ngày chắc chắn đạt trình độ thi.
    </p>
  </section>
  {/if}

  <!-- Mô phỏng tích lũy: sếp tự chỉnh, chỉ để xem, không đổi mục tiêu. -->
  {#if sim && has('sim')}
    <section class="card" aria-labelledby="fp-sim">
      <h2 id="fp-sim">Mô phỏng tích lũy</h2>
      <p class="muted small">Chỉnh thử để xem tích lũy và tải ôn đổi ra sao. Chỉ để xem, mục tiêu không đổi.</p>
      <div class="sim-inputs">
        <label class="field">
          <span class="small">Phút mỗi ngày</span>
          <input class="input" type="number" inputmode="numeric" min="5" max="240" step="5" value={baseInput?.minutes ?? ''} onchange={(e) => setNum('minutes', e.currentTarget.value, 5, 240)} />
        </label>
        <label class="field">
          <span class="small">Từ mới mỗi ngày học</span>
          <input class="input" type="number" inputmode="numeric" min="0" max="60" value={baseInput?.new_per_day?.[0] ?? ''} onchange={(e) => setNum('words', e.currentTarget.value, 0, 60)} />
        </label>
      </div>
      <Segmented
        label="Số ngày học mỗi tuần"
        options={DAY_OPTIONS}
        value={baseInput?.days_per_week ?? 7}
        onchange={(v) => {
          simDays = v;
          resimulate();
        }}
        minItem={48}
      />
      <div class="sim-table" aria-live="polite" aria-busy={simBusy}>
        <table class="small">
          <caption class="small">Kết quả với nhịp đang thử</caption>
          <thead><tr><th>Sau</th><th>Tiếp cận</th><th>Phút cần/ngày học</th><th>Thẻ tồn</th></tr></thead>
          <tbody>
            {#each rows as r (r.days)}
              <tr>
                <td>{r.label}</td>
                <td>{r.items}</td>
                <td>{minutesText(r.minutes)} <span class="faint">(nhiều nhất {minutesText(r.peak)})</span></td>
                <td>{num(r.backlog)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
        <table class="small">
          <caption class="small">Thêm 1 từ mỗi ngày học: được gì, đổi lại gì</caption>
          <thead><tr><th>Sau</th><th>Hiện tại</th><th>Thêm 1 từ</th><th>Chênh lệch</th><th>Phút cần</th></tr></thead>
          <tbody>
            {#each plusRows as r (r.days)}
              <tr>
                <td>{r.label}</td>
                <td>{num(r.base)} từ</td>
                <td>{num(r.plus)} từ</td>
                <td><strong>{signed(r.diff)}</strong></td>
                <td>{minutesText(r.baseMinutes)} → {minutesText(r.plusMinutes)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      </div>
      {#if sim.base.over_budget_days > 0}
        <p class="notice small">Có {sim.base.over_budget_days} ngày học cần nhiều thời gian hơn ngân sách; {sim.base.squeezed_days} ngày phải bớt mục mới vì thẻ ôn chiếm chỗ.</p>
      {:else if sim.base.squeezed_days > 0}
        <p class="muted small">{sim.base.squeezed_days} ngày học phải bớt mục mới vì thẻ ôn chiếm chỗ.</p>
      {/if}
      <p class="small">{plusOneText(sim)}</p>
      <div class="next">
        <p class="eyebrow">Bước tiếp theo</p>
        {#if simOther}
          <button class="btn sm" disabled={applying !== 0} onclick={() => choose({ minutes: simOther })}>
            {applying === simOther ? 'Đang đổi…' : `Đổi mục tiêu thành ${simOther} phút mỗi ngày`}
          </button>
          <p class="faint small">Số từ mới mỗi ngày do app tính từ số phút; ô “Từ mới mỗi ngày học” chỉ để thử.</p>
        {:else}
          <p class="small">Muốn đổi nhịp thì chọn một phương án ở tab Chiến lược; ở đây chỉ để thử. Mục tiêu chỉ đổi khi sếp bấm chọn.</p>
        {/if}
      </div>
      <details class="how">
        <summary class="small">Giả định của phép tính</summary>
        <ul class="muted small">
          {#each sim.assumptions as a (a)}<li>{a}</li>{/each}
        </ul>
      </details>
    </section>
  {/if}
{/if}

<style>
  section {
    display: grid;
    gap: 12px;
  }
  h2 {
    margin: 0;
  }
  .head-row {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    flex-wrap: wrap;
  }
  .metrics {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .metric {
    display: grid;
    gap: 4px;
    align-content: start;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }
  .m-label {
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--muted);
  }
  .m-val {
    font-size: var(--fs-xl);
  }
  .metric.none .m-val {
    font-size: var(--fs-md);
    color: var(--muted);
  }
  .badge.increase {
    background: var(--theme-soft);
    color: var(--theme-ink);
  }
  .badge.ease_backlog,
  .badge.ease_recall {
    background: var(--warn-soft);
    color: var(--warn);
  }
  .badge.theme {
    background: var(--theme);
    color: #fff;
  }
  .verdict-line {
    margin: 0 0 10px;
  }
  .advice {
    display: grid;
    gap: 6px;
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }
  .advice.ai {
    background: var(--theme-soft);
    border-color: color-mix(in srgb, var(--theme) 22%, transparent);
  }
  .advice p {
    margin: 0;
  }
  .adv-head {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }
  .opts {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(220px, 1fr));
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .opt {
    display: grid;
    gap: 6px;
    align-content: start;
    padding: 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
  }
  .opt.rec {
    border-color: var(--theme);
    box-shadow: 0 0 0 1px var(--theme);
  }
  .opt-head {
    display: flex;
    align-items: baseline;
    gap: 8px;
    flex-wrap: wrap;
  }
  .num-lg {
    font-size: var(--fs-xl);
  }
  .num-lg small {
    font-size: var(--fs-sm);
    font-weight: 500;
    color: var(--muted);
  }
  .opt-label {
    margin: 0;
    color: var(--muted);
  }
  dl {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 2px 10px;
    margin: 0;
    font-size: var(--fs-sm);
  }
  dt {
    color: var(--muted);
  }
  dd {
    margin: 0;
  }
  .tradeoff {
    margin: 0;
    padding-top: 6px;
    border-top: 1px solid var(--line);
  }
  .opt .btn {
    justify-self: start;
  }
  .sim-inputs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
  .sim-inputs .field {
    display: grid;
    gap: 4px;
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  .sim-table {
    display: grid;
    gap: 14px;
    overflow-x: auto;
  }
  caption {
    text-align: left;
    font-weight: 600;
    padding-bottom: 4px;
  }
  .conf {
    display: grid;
    gap: 8px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
  }
  .conf p {
    margin: 0;
  }
  .tiers {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .tiers li {
    display: grid;
    gap: 2px;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
  }
  .tiers li.on {
    border-color: var(--theme);
    background: var(--theme-soft);
  }
  .next {
    display: grid;
    gap: 6px;
    justify-items: start;
  }
  .next p {
    margin: 0;
  }
  th,
  td {
    padding: 6px 4px;
    text-align: left;
    border-bottom: 1px solid var(--line);
    vertical-align: top;
  }
  .how summary {
    cursor: pointer;
    color: var(--muted);
    min-height: 32px;
    display: flex;
    align-items: center;
  }
  .how ul {
    margin: 4px 0 0;
    padding-left: 18px;
  }
  .fp-skeleton {
    min-height: 120px;
  }
  .metric .early {
    justify-self: start;
    white-space: normal;
  }
  .load3 {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
    margin: 4px 0 0;
  }
  .load3 > div {
    padding: 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }
  .load3 dt {
    font-size: var(--fs-xs);
    color: var(--muted);
  }
  .load3 dd {
    margin: 2px 0 0;
    font-weight: 650;
  }
</style>

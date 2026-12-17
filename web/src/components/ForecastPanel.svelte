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
    kindsLine,
    yearBasis,
    todayDiffers,
    minutesText,
    adviceFor,
    num,
    moreRows,
    examView,
    signed,
    splitText,
    SIGNAL_LABELS,
    CONFIDENCE_TIERS,
    loadVerdict,
    loadNumbers,
    strategyHeadline,
    kindBars,
    yearKinds,
    daysText,
  } from '../forecast-view.js';
  import { fullDay } from '../dash-view.js';
  import { simVerdict } from '../path-view.js';
  import { shortDate } from '../growth-view.js';

  // `parts`: phần cần hiện (màn Lộ trình chia ba tab, màn Tiến bộ chỉ cần bốn chỉ số):
  // 'metrics' bốn chỉ số, 'load' tải ôn 30 ngày, 'options' ba phương án, 'sim' mô phỏng tích lũy.
  // `strategy`: thẻ chiến lược của màn Lộ trình (`strategyCard`), `etaOptions`: ngày dự kiến theo số phút
  // (`roadmap.simulator.options`), `examDate`: ngày thi (để nói sớm hay chậm).
  let {
    onchanged = () => {},
    parts = ['metrics', 'load', 'options', 'sim'],
    strategy = null,
    etaOptions = [],
    examDate = null,
  } = $props();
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
  const more = $derived(moreRows(sim));
  const exam = $derived(examView(sim));
  const baseInput = $derived(sim?.base?.input ?? null);
  const normal = $derived(fc?.scenarios?.find((s) => s.key === 'normal') ?? null);
  const goalMinutes = $derived(fc?.minutes_per_day ?? null);
  // Số phút đang thử khác mục tiêu: hành động tiếp theo là đổi số phút (sếp duyệt).
  const simOther = $derived(baseInput && goalMinutes != null && baseInput.minutes !== goalMinutes ? baseInput.minutes : null);

  // Chiến lược: phương án đang xem (mặc định phương án Coach khuyên, không có thì nhịp hiện tại).
  let pickKey = $state(null);
  const picked = $derived(
    options.find((o) => o.key === pickKey) ??
      options.find((o) => o.key === advice?.recommend) ??
      options.find((o) => o.current) ??
      options[0] ??
      null,
  );
  const curOpt = $derived(options.find((o) => o.current) ?? null);
  function optionTag(o) {
    if (o.current) return 'Đang áp dụng';
    if (advice?.recommend === o.key) return 'Coach khuyên';
    const d = curOpt ? o.words_year - curOpt.words_year : 0;
    return d > 0 ? `+${num(d)} từ/năm` : o.label;
  }

  // Mô phỏng: một bộ chọn số phút, so với nhịp hiện tại (lần mô phỏng đầu là theo mục tiêu).
  const baseYear = $derived(yearKinds(data?.simulation?.base));
  const trialMinutes = $derived(baseInput?.minutes ?? goalMinutes);
  const minuteChoices = $derived(
    [...new Set([...(etaOptions ?? []).map((o) => o.minutes), ...options.map((o) => o.minutes), trialMinutes].filter((m) => m != null))]
      .sort((a, b) => a - b)
      .map((m) => ({ value: m, label: String(m), sub: 'phút' })),
  );
  const bars = $derived(kindBars(baseYear, yearKinds(sim?.base)));
  const trialEta = $derived((etaOptions ?? []).find((o) => o.minutes === trialMinutes) ?? null);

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
        : ' (mức đích của FSRS, chưa đủ lượt ôn của sếp)'}; học {daysText(fc.days_per_week)} ngày mỗi tuần.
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
  <!-- Chiến lược (nhanxet 12/12 mục 3): kết luận trước, rồi chọn một phương án để xem; so sánh đủ ba
       phương án nằm trong khối gập. Lời AI chỉ hiện khi số liệu nó dùng còn hợp với hôm nay. -->
  <section class="card raised strat-card" aria-labelledby="fp-strat" data-ai-fresh>
    <div class="adv-head">
      <strong class="small coach-name">{brand.features.coach}</strong>
      <span class="muted small">Chiến lược học hiện tại</span>
      {#if advice?.source === 'ai'}<OriginBadge origin="ai" />{/if}
    </div>
    <h2 id="fp-strat" class="headline">{strategyHeadline(advice, options, data.signal?.key)}</h2>
    {#if strategy}<p class="strat-remark">{strategy.remark}</p>{/if}
    {#if advice?.source === 'ai' && advice.reason}<p class="small">{advice.reason}</p>{/if}
    {#if strategy}
      <div class="dates">
        <div>
          <span class="muted small">Ngày thi mục tiêu</span>
          <strong class="num-lg">{fullDay(strategy.exam)}</strong>
        </div>
        <div>
          <span class="muted small">Dự kiến hoàn thành</span>
          <strong class="num-lg" class:late={strategy.late}>{strategy.eta ? fullDay(strategy.eta) : 'Chưa ước được'}</strong>
        </div>
      </div>
      <p class="faint small">{[strategy.gap, strategy.confidence].filter(Boolean).join(' · ')}</p>
    {/if}
  </section>

  <section class="card" aria-labelledby="fp-choose">
    <h2 id="fp-choose">Chọn nhịp học phù hợp</h2>
    <p class="muted small">
      Số phút là tổng mỗi ngày học, đã gồm ôn thẻ cũ và học bài mới{picked?.reading_minutes > 0 ? `, cùng ${num(picked.reading_minutes)} phút đọc` : ''}.
    </p>
    <div class="opt-pick" role="radiogroup" aria-label="Phương án nhịp học">
      {#each options as o (o.key)}
        <button
          type="button"
          role="radio"
          aria-checked={o.key === picked?.key}
          class="opt-chip"
          class:on={o.key === picked?.key}
          onclick={() => (pickKey = o.key)}
        >
          <strong>{o.minutes} <small>phút/ngày</small></strong>
          <span class="small">{optionTag(o)}</span>
        </button>
      {/each}
    </div>
    {#if picked}
      <div class="opt-detail" aria-live="polite">
        <p class="eyebrow">Kiến thức dự kiến tiếp cận sau một năm</p>
        <dl class="big3">
          <div><dt>Từ vựng</dt><dd>{num(picked.words_year)}</dd></div>
          <div><dt>Kanji</dt><dd>{num(picked.kanji_year)}</dd></div>
          <div><dt>Ngữ pháp</dt><dd>{num(picked.grammar_year)}</dd></div>
        </dl>
        {#if yearBasis(picked)}<p class="small year-basis"><strong>{yearBasis(picked)}</strong></p>{/if}
        {#if todayDiffers(picked, data.today_plan)}<p class="muted small">{todayDiffers(picked, data.today_plan)}</p>{/if}
        <!-- Nhanxet 14/12/2026: dự báo một năm đổi theo số đo thật (giây mỗi lượt, ngày học mỗi tuần, tỉ lệ
             nhớ, thời gian giới thiệu), nên nói rõ giả định. Ngày hoàn thành ở Lộ trình dùng cùng bộ mô phỏng
             (Forecast Engine), nên hai con số đi cùng nhau. -->
        {#if fc}
          <p class="muted small assumptions-line">
            Tính theo số đo hiện tại: {Math.max(1, Math.round((fc.ms_per_card ?? 0) / 1000))} giây mỗi lượt trả lời, học {daysText(fc.days_per_week)} ngày mỗi
            tuần, tỉ lệ nhớ {Math.round((fc.recall?.rate ?? 0) * 100)}%. Những số này đổi theo dữ liệu thật nên dự báo còn dao động mạnh
            trong vài tuần đầu. Ngày dự kiến hoàn thành ở Lộ trình dùng cùng bộ mô phỏng và cùng giả định này.
          </p>
        {/if}
        <p class="small">
          Tháng thứ 12 cần trung bình {minutesText(picked.minutes_month12)}/ngày học{picked.over_budget_days > 0
            ? `; ${picked.over_budget_days} ngày trong năm cần hơn ${picked.minutes} phút`
            : ''}.
        </p>
        {#if adviceFor(advice, picked.key)}<p class="small tradeoff">{adviceFor(advice, picked.key)}</p>{/if}
        {#if picked.current}
          <p class="using small">Đang sử dụng nhịp học này</p>
        {:else}
          <button class="btn primary" type="button" disabled={applying !== 0} onclick={() => choose(picked)}>
            {applying === picked.minutes ? 'Đang đổi…' : `Chọn ${picked.minutes} phút mỗi ngày`}
          </button>
        {/if}
      </div>
    {/if}
    <details class="how">
      <summary class="small">So sánh chi tiết cả ba phương án</summary>
      {#if advice?.summary}<p class="small adv-sum">{advice.summary}</p>{/if}
      <ul class="opts">
        {#each options as o (o.key)}
          <li class="opt" class:rec={advice?.recommend === o.key}>
            <div class="opt-head">
              <strong class="num-md">{o.minutes} <small>phút/ngày</small></strong>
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
          </li>
        {/each}
      </ul>
      <p class="faint small">
        Nhịp ở đây là trung bình dài hạn của bộ mô phỏng; “Kế hoạch ngày học tới” ở Phân tích chuyên sâu tính theo lịch ôn thật hôm nay nên có thể khác vài mục.
        Số mục là lượng tiếp cận (đã học lần đầu), không phải lượng đã thuộc. Ngày học hết phạm vi kiến thức không phải
        ngày chắc chắn đạt trình độ thi.
      </p>
    </details>
    {#if advice?.previous}
      <details class="how">
        <summary class="small">Lịch sử chiến lược: lời Coach ngày {shortDate(advice.previous.as_of)}</summary>
        <p class="faint small">Số liệu hôm nay đã khác nhiều so với lúc Coach so sánh nên lời này không còn là lời hiện hành; con số trong lời là số của ngày đó.</p>
        <p class="small">{advice.previous.summary}</p>
        {#if advice.previous.reason}<p class="small">{advice.previous.reason}</p>{/if}
      </details>
    {/if}
  </section>
  {/if}

  <!-- Mô phỏng (nhanxet 12/12 mục 5): một bộ chọn số phút, kết quả đổi theo; bảng tính chi tiết nằm
       trong khối gập. Chỉ để xem, mục tiêu chỉ đổi khi sếp bấm. -->
  {#if sim && has('sim')}
    <section class="card raised sim-card" aria-labelledby="fp-sim">
      <h2 id="fp-sim">Thử thay đổi tương lai</h2>
      <p class="muted small">Khám phá các nhịp học khác nhau mà không đổi kế hoạch thật.</p>
      <p class="sim-now"><strong>{trialMinutes ?? '—'}</strong> phút/ngày</p>
      <Segmented
        label="Số phút học mỗi ngày"
        options={minuteChoices}
        value={trialMinutes}
        onchange={(v) => {
          simMinutes = v;
          resimulate();
        }}
        minItem={56}
      />
      <div class="sim-result" aria-live="polite" aria-busy={simBusy}>
        <p class="eyebrow">Sau một năm, sếp có thể tiếp cận</p>
        <ul class="bars">
          {#each bars as b (b.key)}
            <li>
              <div class="bar-head">
                <span class="small">{b.label}</span>
                <strong class="bar-val">{num(b.value)}</strong>
                {#if b.diff !== 0}<span class="small diff" class:down={b.diff < 0}>{signed(b.diff)}</span>{/if}
              </div>
              <div class="bar" aria-hidden="true">
                <span class="seg cur" style="width: {b.cur * 100}%"></span>
                {#if b.extra > 0}<span class="seg extra" style="width: {b.extra * 100}%"></span>{/if}
              </div>
            </li>
          {/each}
        </ul>
        {#if bars.some((b) => b.diff > 0)}
          <p class="legend small"><span class="key cur" aria-hidden="true"></span>Nhịp hiện tại <span class="key extra" aria-hidden="true"></span>Phần tăng thêm</p>
        {/if}
        <p class="faint small">Đây là lượng kiến thức tiếp cận, không phải lượng đã thuộc.</p>
        {#if trialEta}
          {@const v = simVerdict(trialEta)}
          <div class="eta-line">
            <span class="muted small">Dự kiến hoàn thành phạm vi học và củng cố</span>
            <strong class:late={v.tone === 'late'}>{trialEta.date ? fullDay(trialEta.date) : 'Chưa ước được'}</strong>
            {#if v.text && examDate}<span class="small verdict {v.tone}">{v.text}</span>{/if}
          </div>
        {/if}
      </div>
      {#if exam}
        <div class="exam">
          <h3>Tới ngày thi, còn {num(exam.daysLeft)} ngày</h3>
          <p class="small muted">Với {exam.minutes} phút mỗi ngày, phần học được trên phần còn phải học</p>
          <ul class="bars">
            {#each exam.rows as r (r.key)}
              <li>
                <div class="bar-head">
                  <span class="small">{r.label}</span>
                  <strong class="bar-val">{r.text}</strong>
                </div>
                <div class="bar" aria-hidden="true"><span class="seg cur" style="width: {r.share * 100}%"></span></div>
              </li>
            {/each}
          </ul>
          <p class="small">{exam.line}</p>
          {#if exam.tryMinutes}
            <button
              class="btn sm sec"
              type="button"
              onclick={() => {
                simMinutes = exam.tryMinutes;
                simWords = null;
                resimulate();
              }}>Xem thử {exam.tryMinutes} phút mỗi ngày</button
            >
          {/if}
        </div>
      {/if}
      {#if more.length}
        <div class="more">
          <h3>Học thêm vài phút thì được gì</h3>
          <p class="small muted">So với {trialMinutes} phút mỗi ngày, sau một năm</p>
          <ul>
            {#each more as m (m.minutes)}
              <li>
                <strong class="m-extra">{m.label}</strong>
                <div>
                  <p><strong>{m.gain}</strong>{#if m.earlier}<span class="small">, xong phạm vi {m.earlier}</span>{/if}</p>
                  <p class="small muted">{m.detail}</p>
                  <p class="small muted">Đổi lại {m.cost}</p>
                </div>
              </li>
            {/each}
          </ul>
        </div>
      {/if}
      {#if sim.base.over_budget_days > 0}
        <p class="notice small">Có {sim.base.over_budget_days} ngày học cần nhiều thời gian hơn ngân sách; {sim.base.squeezed_days} ngày phải bớt mục mới vì thẻ ôn chiếm chỗ.</p>
      {/if}
      <div class="next">
        {#if simOther}
          <button class="btn sm" disabled={applying !== 0} onclick={() => choose({ minutes: simOther })}>
            {applying === simOther ? 'Đang đổi…' : `Đổi mục tiêu thành ${simOther} phút mỗi ngày`}
          </button>
        {:else}
          <p class="faint small">Đây là số phút trong mục tiêu hiện tại. Mục tiêu chỉ đổi khi sếp bấm chọn.</p>
        {/if}
      </div>
      <details class="how">
        <summary class="small">Xem bảng tính chi tiết</summary>
        <div class="sim-inputs">
          <label class="field">
            <span class="small">Từ mới mỗi ngày học</span>
            <input class="input" type="number" inputmode="numeric" min="0" max="60" value={baseInput?.new_per_day?.[0] ?? ''} onchange={(e) => setNum('words', e.currentTarget.value, 0, 60)} />
          </label>
        </div>
        <Segmented
          label="Số ngày học mỗi tuần"
          options={DAY_OPTIONS}
          value={Math.round(baseInput?.days_per_week ?? 7)}
          onchange={(v) => {
            simDays = v;
            resimulate();
          }}
          minItem={48}
        />
        <div class="sim-table">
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
        </div>
        <p class="faint small">Số từ mới mỗi ngày do app tính từ số phút; ô “Từ mới mỗi ngày học” chỉ để thử.</p>
        <ul class="muted small assumptions">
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
  /* ---- Chiến lược: kết luận trước ---- */
  .strat-card {
    gap: 10px;
  }
  .coach-name {
    color: var(--theme-ink);
  }
  .headline {
    font-size: var(--fs-xl);
    line-height: 1.3;
  }
  .strat-remark {
    margin: 0;
  }
  .strat-card p {
    margin: 0;
  }
  .dates {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
    margin-top: 4px;
  }
  .dates > div {
    display: grid;
    gap: 2px;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }
  .late {
    color: var(--warn);
  }
  .opt-pick {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(0, 1fr));
    grid-auto-flow: column;
    gap: 8px;
  }
  .opt-chip {
    display: grid;
    gap: 2px;
    justify-items: start;
    align-content: start;
    min-height: 64px;
    padding: 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--card);
    color: inherit;
    font: inherit;
    text-align: left;
    cursor: pointer;
    transition: border-color 0.15s, background-color 0.15s;
  }
  .opt-chip strong {
    font-size: var(--fs-lg);
    line-height: 1.15;
  }
  .opt-chip strong small {
    display: block;
    font-size: var(--fs-xs);
    font-weight: 500;
    color: var(--muted);
  }
  .opt-chip > span {
    color: var(--muted);
    line-height: 1.3;
  }
  .opt-chip.on {
    border-color: var(--theme);
    background: var(--theme-soft);
    box-shadow: 0 0 0 1px var(--theme);
  }
  .opt-chip:focus-visible {
    outline: 2px solid var(--theme);
    outline-offset: 2px;
  }
  .opt-detail {
    display: grid;
    gap: 8px;
    justify-items: start;
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }
  .opt-detail p {
    margin: 0;
  }
  .big3 {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 8px;
    width: 100%;
  }
  .big3 > div {
    display: flex;
    flex-direction: column-reverse;
    gap: 0;
  }
  .big3 dd {
    font-size: var(--fs-xl);
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }
  .big3 dt {
    font-size: var(--fs-xs);
  }
  .using {
    color: var(--theme-ink);
    font-weight: 600;
  }
  .adv-sum {
    margin: 8px 0;
  }
  .num-md {
    font-size: var(--fs-lg);
  }
  .num-md small {
    font-size: var(--fs-xs);
    font-weight: 500;
    color: var(--muted);
  }
  .how .opts {
    margin-top: 8px;
  }
  .how > p {
    margin: 8px 0 0;
  }

  /* ---- Mô phỏng ---- */
  .sim-card p {
    margin: 0;
  }
  .sim-now {
    font-size: var(--fs-lg);
  }
  .sim-now strong {
    font-size: var(--fs-2xl);
    font-variant-numeric: tabular-nums;
  }
  .sim-result {
    display: grid;
    gap: 10px;
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }
  .bars {
    display: grid;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .bar-head {
    display: flex;
    align-items: baseline;
    gap: 8px;
  }
  .bar-head > span:first-child {
    min-width: 72px;
    color: var(--muted);
  }
  .bar-val {
    font-size: var(--fs-lg);
    font-variant-numeric: tabular-nums;
  }
  .diff {
    color: var(--theme-ink);
    font-weight: 600;
  }
  .diff.down {
    color: var(--warn);
  }
  .bar {
    display: flex;
    gap: 2px;
    height: 8px;
    margin-top: 4px;
  }
  .seg {
    height: 100%;
    border-radius: 4px;
    transition: width 0.35s ease;
  }
  .seg.cur,
  .key.cur {
    background: color-mix(in srgb, var(--theme) 45%, var(--card));
  }
  .seg.extra,
  .key.extra {
    background: var(--theme);
  }
  .legend {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    color: var(--muted);
  }
  .key {
    display: inline-block;
    width: 10px;
    height: 10px;
    border-radius: 3px;
  }
  .key.extra {
    margin-left: 8px;
  }
  .eta-line {
    display: grid;
    gap: 2px;
    padding-top: 8px;
    border-top: 1px solid var(--line);
  }
  .eta-line strong {
    font-size: var(--fs-lg);
  }
  .verdict.early {
    color: var(--theme-ink);
  }
  .verdict.late {
    color: var(--warn);
  }
  .exam,
  .more {
    display: grid;
    gap: 8px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }
  .exam .btn {
    justify-self: start;
  }
  .exam h3,
  .exam p,
  .more h3,
  .more p {
    margin: 0;
  }
  .more ul {
    display: grid;
    gap: 10px;
    margin: 0;
    padding: 0;
    list-style: none;
  }
  .more li {
    display: grid;
    grid-template-columns: 5.5em 1fr;
    gap: 8px;
  }
  .m-extra {
    color: var(--theme-ink);
  }
  .assumptions {
    margin: 8px 0 0;
    padding-left: 18px;
  }
  .how .sim-inputs,
  .how .sim-table {
    margin-top: 10px;
  }
  @media (prefers-reduced-motion: reduce) {
    .seg,
    .opt-chip {
      transition: none;
    }
  }
</style>

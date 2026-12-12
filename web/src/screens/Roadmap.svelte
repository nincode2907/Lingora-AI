<script>
  /**
   * Lộ trình (Lingora Path) kể như một hành trình có đường đi, không phải bản kế hoạch dự án.
   *   Trên cùng: mục tiêu làm tiêu đề, chương đang ở (tiến độ riêng) và nút «Bắt đầu».
   *   Giữa: đường đi uốn lượn qua các chương (cấp JLPT), mỗi chương gồm các nút nhỏ chừng 3–5 ngày học;
   *   cột bên (màn rộng) là chi tiết nút đang xem, trên điện thoại chi tiết hiện ở tấm trượt.
   *   Dưới: bảng «nếu học N phút mỗi ngày» (chỉ xem thử), bài kế tiếp, và khối gập «Dự báo, độ phủ và
   *   cách tính».
   * Ba trạng thái: chưa có mục tiêu; có mục tiêu mà bài dò chưa xong (đường mờ mời làm bài dò); đã chốt.
   * Mọi số do máy chủ tính bằng luật (kể cả bảng mô phỏng, nên màn hình không có công thức riêng);
   * màn hình chỉ hiển thị và không tự đưa ra kết luận khi máy chủ chưa ước được ngày.
   */
  import { patternName } from '../grammar-view.js';
  import { onMount } from 'svelte';
  import { flashFresh, onAiDone } from '../ai-watch.js';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import { localToday } from '../onboarding.js';
  import { daysUntil, examCountdown, fullDay, goalHeadline, ratio, shortDay } from '../dash-view.js';
  import {
    chapterTotals,
    currentNode,
    doneRatio,
    findNode,
    ghostPath,
    scopeCoverage,
    simVerdict,
    strategyCard,
    unitsStatus,
  } from '../path-view.js';
  import PathMap from '../components/PathMap.svelte';
  import PathNodeDetail from '../components/PathNodeDetail.svelte';
  import Segmented from '../components/Segmented.svelte';
  import ScienceIndicator from '../components/ScienceIndicator.svelte';
  import ForecastPanel from '../components/ForecastPanel.svelte';
  import RadarPanel from '../components/RadarPanel.svelte';

  // Có số cũ trong bộ nhớ thì hiện ngay, không phát lại hiệu ứng vào màn.
  const cached = peek('/roadmap');
  const rv = cached ? '' : 'reveal';

  let data = $state(cached?.roadmap ?? null);
  let reviews = $state(cached?.reviews ?? []);
  let error = $state('');
  let busyReview = $state(0);
  let loaded = $state(Boolean(cached));
  // Có mục tiêu mà lộ trình chưa chốt (khảo sát và bài dò còn dở).
  let surveyPending = $state(Boolean(cached?.survey_pending));
  // Mục tiêu và tiến độ khảo sát, chỉ cần khi lộ trình chưa chốt (/roadmap khi đó không kèm mục tiêu).
  let meta = $state(peek('/goal') ?? null);
  // Khối «Dự báo, độ phủ và cách tính»: mở sẵn trên màn rộng, gập trên điện thoại.
  const wideQuery = typeof matchMedia === 'function' ? matchMedia('(min-width: 1024px)') : null;
  let wide = $state(wideQuery?.matches ?? false);
  let moreOpen = $state(false);
  // Ba tab của màn (nhanxet Phần 3). Nhớ tab đang xem trong phiên để quay lại (Back) không về tab đầu.
  const TABS = [
    { value: 'journey', label: 'Hành trình' },
    { value: 'strategy', label: 'Chiến lược' },
    { value: 'simulate', label: 'Mô phỏng' },
  ];
  const TAB_KEY = 'lingora:roadmap-tab';
  let tab = $state(readTab());
  function readTab() {
    try {
      const t = sessionStorage.getItem(TAB_KEY);
      return TABS.some((x) => x.value === t) ? t : 'journey';
    } catch {
      return 'journey';
    }
  }
  function setTab(v) {
    tab = v;
    try {
      sessionStorage.setItem(TAB_KEY, v);
    } catch {
      // Không nhớ được thì thôi.
    }
  }
  // Nút đang xem (mặc định nút hiện tại) và tấm trượt chi tiết trên điện thoại.
  let selectedId = $state(null);
  let sheetOpen = $state(false);
  // Số phút mỗi ngày đang xem thử trong bảng mô phỏng (null: số phút mục tiêu).
  let simMinutes = $state(null);

  async function load() {
    try {
      const r = await api.roadmap();
      data = r.roadmap;
      reviews = r.reviews ?? [];
      surveyPending = Boolean(r.survey_pending);
      if (surveyPending) {
        try {
          meta = await api.goal();
        } catch {
          // Không có mục tiêu thì màn vẫn mời làm khảo sát.
        }
      }
    } catch (e) {
      error = e.message;
    } finally {
      loaded = true;
    }
  }
  // Coach soạn xong ở nền (Unit, nhận định nhịp học, rà lộ trình): tải lại, phần đổi nháy nhẹ.
  onMount(() =>
    onAiDone(async () => {
      const before = JSON.stringify([data?.path, data?.strategy, reviews]);
      await load();
      if (JSON.stringify([data?.path, data?.strategy, reviews]) !== before) flashFresh();
    }),
  );

  onMount(() => {
    load();
    const onWide = () => (wide = wideQuery.matches);
    wideQuery?.addEventListener('change', onWide);
    return () => wideQuery?.removeEventListener('change', onWide);
  });

  const pending = $derived(reviews.filter((r) => r.status === 'pending'));
  const goal = $derived(data?.goal ?? meta?.goal ?? null);
  const examDays = $derived(goal?.exam_date ? daysUntil(goal.exam_date, localToday()) : null);
  const path = $derived(data?.path ?? { chapters: [], current_chapter: null, current_node: null });
  const chapters = $derived(path.chapters);
  const curCh = $derived(path.current_chapter !== null ? (chapters[path.current_chapter] ?? null) : null);
  const curTotals = $derived(curCh ? chapterTotals(curCh) : { total: 0, done: 0 });
  const viewing = $derived(
    (selectedId && findNode(path, selectedId)) || currentNode(path) || null,
  );
  // Chỉ kết luận «không kịp thi» khi máy chủ đã ước được ngày; chưa ước được thì không phán.
  const missesExam = $derived(Boolean(data?.eta.date) && data.eta.fits_exam === false);
  const today = localToday();
  const sim = $derived(data?.simulator ?? null);
  const simOptions = $derived((sim?.options ?? []).map((o) => ({ value: o.minutes, label: String(o.minutes), sub: 'phút' })));
  const simNow = $derived(sim?.options.find((o) => o.current) ?? null);
  const simPick = $derived(sim?.options.find((o) => o.minutes === (simMinutes ?? simNow?.minutes)) ?? simNow);
  const verdict = $derived(simVerdict(simPick));
  const strategy = $derived(strategyCard(data));
  const unitsNote = $derived(unitsStatus(path));

  function pick(id) {
    selectedId = id;
    if (!wide) sheetOpen = true;
  }

  function onSheetKey(e) {
    if (e.key === 'Escape') sheetOpen = false;
  }

  async function decide(id, approve) {
    busyReview = id;
    error = '';
    try {
      if (approve) await api.approveReview(id);
      else await api.rejectReview(id);
      await load();
    } catch (e) {
      if (e.code === 'review_outdated') {
        // Máy chủ đã đánh dấu đề xuất «cũ»: tải lại để nó rời khỏi danh sách chờ duyệt.
        await load();
        error = 'Đề xuất này đã cũ vì mục tiêu đã đổi.';
      } else {
        error = e.message;
      }
    } finally {
      busyReview = 0;
    }
  }

  const KIND_LABELS = { word: 'Từ', kanji: 'Chữ Hán', grammar: 'Mẫu' };

  function when(ts) {
    return new Date(ts).toLocaleString('vi-VN', { dateStyle: 'medium', timeStyle: 'short' });
  }

  /** Tên đích đến ở cuối hành trình. */
  function destination(g) {
    return g?.kind === 'jlpt' && g.target_level ? `Kỳ thi JLPT N${g.target_level}` : goalHeadline(g);
  }
</script>

<!-- Phần đầu của hành trình: nhãn Lingora Path, mục tiêu làm tiêu đề, nhịp học và đếm ngược kỳ thi. -->
{#snippet heading(g, canChange = false)}
  <p class="eyebrow path">{brand.features.path}</p>
  <h1>{goalHeadline(g)}</h1>
  <div class="method-chip"><ScienceIndicator id="goal-chunking" situation="roadmap_unit" /></div>
  <p class="meta">
    <span>{g.minutes_per_day} phút/ngày</span>
    {#if examDays !== null}<span class="dotsep" aria-hidden="true">·</span><strong class="exam-left" class:past={examDays < 0}>{examCountdown(examDays)}</strong>{/if}
  </p>
  {#if g.exam_date || canChange}
    <p class="faint small exam-date">
      {#if g.exam_date}Ngày thi {fullDay(g.exam_date)}{/if}
      {#if g.exam_date && canChange}<span aria-hidden="true"> · </span>{/if}
      {#if canChange}<a href="#/onboarding">Đổi mục tiêu</a>{/if}
    </p>
  {/if}
{/snippet}

{#snippet flag()}
  <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
    <path d="M5 21V4" /><path d="M5 4h11l-2 4 2 4H5" />
  </svg>
{/snippet}

{#snippet tick()}
  <svg width="12" height="12" viewBox="0 0 12 12" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2.5 6.2 5 8.6l4.5-5" /></svg>
{/snippet}

{#snippet steps(goalDone, placementDone)}
  <ol class="mini-steps" aria-label="Tiến độ khảo sát">
    <li class:done={goalDone} class:on={!goalDone}><span class="n">{#if goalDone}{@render tick()}{:else}1{/if}</span>Mục tiêu</li>
    <li class:done={placementDone} class:on={goalDone && !placementDone}><span class="n">{#if placementDone}{@render tick()}{:else}2{/if}</span>Bài dò</li>
    <li class:on={placementDone}><span class="n">3</span>Lộ trình</li>
  </ol>
{/snippet}

<!-- Đích đến ở cuối đường. -->
{#snippet goalEnd(g)}
  <div class="goal-end">
    <span class="flag-ico" aria-hidden="true">{@render flag()}</span>
    <div>
      <span class="eyebrow">Đích đến</span>
      <strong>{destination(g)}</strong>
      {#if g.exam_date}
        <span class="muted small">{fullDay(g.exam_date)}{examDays !== null ? ` · ${examCountdown(examDays).toLowerCase()}` : ''}</span>
      {/if}
    </div>
  </div>
{/snippet}

<svelte:window onkeydown={onSheetKey} />

{#if error}<p class="error">{error}</p>{/if}

{#if !loaded}
  <div class="stack-lg" aria-busy="true" aria-label="Đang tải">
    <div class="skeleton sk-block" style="height: 300px"></div>
    <div class="layout-main-side">
      <div class="skeleton sk-block" style="height: 360px"></div>
      <div class="skeleton sk-block" style="height: 240px"></div>
    </div>
  </div>
{:else if !data && !error && !goal}
  <!-- Chưa có mục tiêu: lời mời bắt đầu khảo sát, kèm đường mờ để thấy hành trình sẽ ra sao. -->
  <div class="stack-lg">
    <section class="card raised hero start {rv}">
      <p class="eyebrow path">{brand.features.path}</p>
      <h1 class="start-title">Hành trình bắt đầu từ một mục tiêu</h1>
      <p class="muted lead">
        Cho {brand.features.path} biết sếp muốn đạt gì và mỗi ngày học được bao lâu. Lộ trình, cột mốc và ngày dự kiến sẽ được tính ngay trên máy của sếp.
      </p>
      {@render steps(false, false)}
      <a class="btn primary lg" href="#/onboarding">Bắt đầu khảo sát</a>
    </section>
    <section class="card {rv}" style="--i: 1" aria-label="Hành trình sẽ xếp sau bài dò">
      <div class="row between head-row">
        <h2>Hành trình của sếp</h2>
        <span class="badge">sẽ xếp sau bài dò</span>
      </div>
      <PathMap path={ghostPath(null)} ghost />
    </section>
  </div>
{:else if !data && !error && goal}
  <!-- Có mục tiêu, bài dò chưa xong: khung hành trình mời làm bài dò. -->
  {@const placementDone = Boolean(meta?.placement_done)}
  <div class="stack-lg">
    <section class="card raised hero {rv}">
      <div class="hero-grid">
        <div class="head">
          {@render heading(goal)}
          {@render steps(true, placementDone)}
        </div>
        <div class="stage-panel next-step">
          <p class="eyebrow">Bước tiếp theo</p>
          {#if placementDone}
            <h2>Bài dò đã nộp</h2>
            <p class="muted">Kết quả đã được ghi. Bước cuối là lập lộ trình: chương, cột mốc và ngày dự kiến.</p>
            <a class="btn primary lg block" href="#/onboarding">Lập lộ trình</a>
          {:else}
            <h2>Làm bài dò đầu vào</h2>
            <p class="muted">Bài dò cho {brand.features.path} biết sếp đã nắm những gì, để lộ trình không bắt sếp học lại phần đã biết và nút đầu tiên bắt đầu đúng chỗ.</p>
            <a class="btn primary lg block" href="#/onboarding">Làm tiếp bài dò (~20 câu)</a>
            <p class="faint small fine">Chọn đáp án, hoặc “Không biết” khi không chắc. Kết quả chỉ để xếp lộ trình, không chấm điểm.</p>
          {/if}
        </div>
      </div>
    </section>

    <div class="layout-main-side">
      <section class="card {rv}" style="--i: 1" aria-label="Hành trình sẽ xếp sau bài dò">
        <div class="row between head-row">
          <h2>Hành trình của sếp</h2>
          <span class="badge">sẽ xếp sau bài dò</span>
        </div>
        <PathMap path={ghostPath(goal)} ghost />
        {@render goalEnd(goal)}
      </section>

      <section class="card {rv}" style="--i: 2">
        <h2>Sau bài dò sếp sẽ có</h2>
        <ul class="gains">
          <li>
            <span class="g-ico" aria-hidden="true">1</span>
            <div><strong>Các chương theo cấp JLPT</strong><span class="muted small">Mỗi chương chia thành những chặng nhỏ chừng 3–5 ngày học.</span></div>
          </li>
          <li>
            <span class="g-ico" aria-hidden="true">2</span>
            <div><strong>Chặng gần nhất vừa sức</strong><span class="muted small">Chỉ vài chục mục, biết rõ là những mục nào.</span></div>
          </li>
          <li>
            <span class="g-ico" aria-hidden="true">3</span>
            <div><strong>Ngày dự kiến hoàn thành phạm vi học và củng cố</strong><span class="muted small">Tính từ nhịp học thật của sếp, kèm bảng so sánh số phút mỗi ngày.</span></div>
          </li>
        </ul>
        <a class="btn link sm change" href="#/onboarding">Mục tiêu chưa đúng? Chỉnh lại</a>
      </section>
    </div>
  </div>
{:else if data}
  <div class="stack-lg">
    <!-- Ba tab (nhanxet Phần 3): Hành trình là mặc định, đủ để biết đang ở đâu, đi tới đâu, bước kế tiếp;
         Chiến lược và Mô phỏng chỉ mở khi sếp muốn chỉnh kế hoạch. Không bỏ công cụ nào, chỉ đổi chỗ. -->
    <div class="tabs {rv}">
      <Segmented label="Phần của lộ trình" options={TABS} value={tab} onchange={setTab} />
    </div>

    {#if tab === 'journey'}
      <!-- Mục tiêu, một câu của Coach, chặng đang học và một hành động. -->
      <section class="card raised hero {rv}" data-ai-fresh>
        <div class="hero-grid">
          <div class="head">
            {@render heading(data.goal, true)}
            {#if data.skipped_labels.length}<p class="muted small skipped">Tạm bỏ: {data.skipped_labels.join(', ')}</p>{/if}
            {#if strategy}
              <p class="small coach-line"><strong>{brand.features.coach}:</strong> {strategy.remark}</p>
            {:else if missesExam}
              <p class="small coach-line">Theo nhịp hiện tại, ngày dự kiến <strong>{fullDay(data.eta.date)}</strong> đang sau ngày thi.</p>
            {/if}
            <button class="btn link sm to-strategy" type="button" onclick={() => setTab('strategy')}>Xem chiến lược học ›</button>
          </div>

          <div class="stage-panel">
            {#if curCh}
              <p class="eyebrow">Chặng đang học · N{curCh.level}</p>
              <h2>{curCh.title}</h2>
              <div class="pct-row">
                <span class="num-xl">{Math.round(doneRatio(curTotals.done, curTotals.total) * 100)}%</span>
                <span class="muted small">{curTotals.done}/{curTotals.total} mục của chương</span>
              </div>
              <div class="progress" style="--p: {doneRatio(curTotals.done, curTotals.total)}"></div>
            {:else if chapters.length}
              <p class="eyebrow">Hành trình</p>
              <h2>Sếp đã đi hết các chương</h2>
              <p class="muted small">Mọi mục trong phạm vi mục tiêu đã được học. Giữ nhịp ôn để chúng vững.</p>
            {:else}
              <p class="eyebrow">Hành trình</p>
              <h2>Chưa có chương mới</h2>
              <p class="muted small">Không còn mục mới trong phạm vi mục tiêu. Sếp vẫn có thể ôn và học thêm mỗi ngày.</p>
            {/if}
            <a class="btn primary lg block" href="#/">Vào bài học hôm nay</a>
          </div>
        </div>
      </section>

    {#if pending.length}
      <section class="card review-card {rv}" style="--i: 1">
        <div class="row between head-row">
          <h2>Đề xuất rà hằng tuần</h2>
          <span class="badge warn">{pending.length} chờ duyệt</span>
        </div>
        <p class="muted small">AI chỉ đề xuất; chỉ khi sếp duyệt thì mới áp dụng.</p>
        <ul class="list">
          {#each pending as r (r.id)}
            <li class="review">
              <p><strong>{r.summary_vi}</strong></p>
              <p class="muted small">
                {#if r.current_minutes !== null}{r.current_minutes} → {/if}{r.minutes_per_day} phút/ngày · {r.reason_vi}
              </p>
              <div class="actions">
                <button class="btn primary sm" type="button" disabled={busyReview === r.id} onclick={() => decide(r.id, true)}>Duyệt</button>
                <button class="btn sm" type="button" disabled={busyReview === r.id} onclick={() => decide(r.id, false)}>Từ chối</button>
              </div>
            </li>
          {/each}
        </ul>
      </section>
    {/if}

      <!-- Knowledge Radar: chỉ chiếm chỗ khi có phát hiện; thẻ đầy đủ nằm ở Chiến lược › phân tích. -->
      <RadarPanel hideQuiet />

      <!-- Đường đi (trái) và chi tiết chặng (phải, dính khi cuộn trên màn rộng). -->
      <div class="path-grid">
        <section class="card path-card {rv}" style="--i: 2" aria-label="Đường đi" data-ai-fresh>
          <div class="row between head-row">
            <h2>Con đường phía trước</h2>
            {#if chapters.length}<span class="muted small">{chapters.length} chương</span>{/if}
          </div>
          {#if unitsNote && chapters.length && path.units_status !== 'ready'}
            <p class="units-note small">
              <strong>{unitsNote.label}.</strong> <span class="muted">{unitsNote.text}</span>
            </p>
          {/if}
          {#if chapters.length}
            <PathMap {path} selected={viewing?.node.id ?? null} onselect={pick} />
            {@render goalEnd(data.goal)}
          {:else}
            <p class="muted">Chưa có chương: không còn mục mới trong phạm vi mục tiêu.</p>
          {/if}
        </section>

        <aside class="side sticky-side {rv}" style="--i: 3">
          {#if viewing}
            <section class="card detail-card" aria-label="Chi tiết chặng">
              {#key viewing.node.id}
                <PathNodeDetail node={viewing.node} chapter={viewing.chapter} perDay={data.pace.per_day} />
              {/key}
            </section>
          {/if}
        </aside>
      </div>
    {:else if tab === 'strategy'}
      <!-- Kết luận trước: ngày thi, ngày dự kiến, lời Coach, độ tin cậy; rồi các phương án nhịp học. -->
      <section class="card raised {rv}" data-ai-fresh>
        <h2 class="tab-title">Chiến lược đến mục tiêu</h2>
        {#if strategy}
        <!-- Chiến lược đến ngày thi: hai ngày, một câu nhận định do app soạn từ số liệu, độ tin cậy. -->
        <div class="strategy" aria-label={strategy.title}>
          <p class="eyebrow">{strategy.title}</p>
          <div class="strat-nums">
            <div>
              <span class="muted small">Ngày thi mục tiêu</span>
              <strong class="num-lg">{fullDay(strategy.exam)}</strong>
            </div>
            <div>
              <span class="muted small">Dự kiến hoàn thành</span>
              <strong class="num-lg" class:late={strategy.tone === 'late'}>{strategy.eta ? fullDay(strategy.eta) : 'Chưa ước được'}</strong>
            </div>
            {#if strategy.gap}<span class="badge" class:warn={strategy.late}>{strategy.gap}</span>{/if}
          </div>
          <p class="small strat-remark"><strong>{brand.features.coach}:</strong> {strategy.remark}</p>
          <p class="faint small">
            Độ tin cậy: {strategy.confidence}
            {#if strategy.late && sim && simPick}
              <span aria-hidden="true"> · </span>
              <button class="btn link sm" type="button" onclick={() => setTab('simulate')}>Thử số phút khác ›</button>
            {/if}
          </p>
        </div>
        {/if}
        <p class="small fc-plain">
          {#if data.eta.date}
            Theo nhịp hiện tại: học hết <strong>{fullDay(data.eta.intro_done)}</strong>, hoàn thành cả củng cố khoảng <strong>{fullDay(data.eta.date)}</strong>{data.eta.fits_exam === true ? ', trước ngày thi.' : data.eta.fits_exam === false ? ', sau ngày thi.' : '.'}
          {:else}
            Cần thêm dữ liệu học để ước ngày hoàn thành. {data.eta.note}
          {/if}
        </p>
        {#each data.warnings as w (w)}
          <p class="notice small warn-line"><strong>Lưu ý nếu sếp thi:</strong> {w}</p>
        {/each}
      </section>

      <ForecastPanel parts={['options']} onchanged={load} />

      <!-- Phân tích chuyên sâu: mặc định gập. -->
      <details class="card more {rv}" bind:open={moreOpen}>
        <summary>
          <span>
            <strong>Phân tích chuyên sâu</strong>
            <span class="muted small sub-sum">Tải ôn 30 ngày, cách tính, độ phủ, lỗ hổng, bài kế tiếp, các bản lộ trình</span>
          </span>
          <svg class="chev" width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
        </summary>
        {#if moreOpen}
          <div class="deep stack-lg">
            <ForecastPanel parts={['load']} onchanged={load} />
            <RadarPanel />
      <!-- Bài kế tiếp: việc cụ thể sắp học, kèm lý do chọn (chi tiết nâng cao). -->
      <section>
        <div class="head-row">
          <h2>Bài kế tiếp</h2>
          <p class="muted small quota" title="Suất mục mới của ngày học tới, tính theo lịch ôn thật hôm nay; khác nhịp trung bình dài hạn ở Ba phương án.">Kế hoạch ngày học tới: {data.quota.words} từ · {data.quota.grammar} mẫu · {data.quota.kanji} chữ Hán</p>
        </div>
        {#if data.next_items.length}
          <ul class="list next">
            {#each data.next_items.slice(0, 5) as n (n.item_id)}
              <li>
                <details class="why">
                  <summary>
                    <span class="ja word">{n.text}</span>
                    <span class="row tags">
                      <span class="badge">{KIND_LABELS[n.kind] ?? n.kind}</span>
                      {#if n.level}<span class="badge">N{n.level}</span>{/if}
                      <span class="muted small day">{n.day === today ? 'Hôm nay' : shortDay(n.day)}</span>
                    </span>
                  </summary>
                  <p class="muted small">{n.reason}</p>
                </details>
              </li>
            {/each}
          </ul>
          <p class="muted small foot">Chạm một mục để xem vì sao nó được chọn.</p>
        {:else}
          <p class="muted">Chưa có bài mới phù hợp.</p>
        {/if}
      </section>
      <div class="more-grid">
        <div class="stack-lg">
          <section class="forecast">
            <p class="eyebrow">Dự báo</p>
            {#if data.eta.date}<p class="muted small">Ngày dự kiến hoàn thành phạm vi học và củng cố = ngày học hết ({fullDay(data.eta.intro_done)}) cộng khoảng {data.eta.solid_lag_days} ngày đệm để củng cố. Đây là ước tính từ nhịp học và lịch ôn mô phỏng, không phải ngày chắc chắn đỗ (bốn chỉ số ghi nhớ, vận dụng, sẵn sàng thi ở màn Tiến bộ).</p>{/if}
            <details class="how">
              <summary>Cách ước tính</summary>
              <p class="muted small">{data.eta.note}</p>
              <p class="muted small">
                Nhịp: {data.pace.per_day.toFixed(1)} mục mới/ngày ({data.pace.basis === 'observed'
                  ? 'theo 7 ngày học gần nhất'
                  : 'theo kế hoạch, chưa đủ 7 ngày học thật'}). Số mục mới mỗi ngày tính từ số phút: trừ thời gian ôn và bài đọc, mỗi thẻ mới còn kéo theo các lượt ôn những ngày sau nên số mục được giữ ở mức học đều được lâu dài. Danh sách JLPT là của cộng đồng nên tổng số mục “đáng học” có
                thể lệch; ngày này là ước tính.
              </p>
              {#each data.notes as n (n)}<p class="muted small">{n}</p>{/each}
            </details>
          </section>

          <section>
            <h3>Độ phủ từng cấp</h3>
            <ul class="cov">
              {#each scopeCoverage(data.coverage, data.goal) as c (c.level)}
                <li>
                  <strong>N{c.level}</strong>
                  <div class="cov-row">
                    <div class="row between">
                      <span class="muted small">Từ vựng</span>
                      <span class="muted small">{c.words_percent}% · {c.words.known + c.words.solid}/{c.words.total}</span>
                    </div>
                    <div class="progress" style="--p: {ratio(c.words_percent)}"></div>
                  </div>
                  {#if c.grammar.total > 0}
                    <div class="cov-row">
                      <div class="row between">
                        <span class="muted small">Ngữ pháp</span>
                        <span class="muted small">{c.grammar_percent}% · {c.grammar.known + c.grammar.solid}/{c.grammar.total}</span>
                      </div>
                      <div class="progress" style="--p: {ratio(c.grammar_percent)}"></div>
                    </div>
                  {/if}
                  {#if c.kanji.total > 0}
                    <div class="cov-row">
                      <div class="row between">
                        <span class="muted small">Chữ Hán</span>
                        <span class="muted small">{c.kanji_percent}% · {c.kanji.known + c.kanji.solid}/{c.kanji.total}</span>
                      </div>
                      <div class="progress" style="--p: {ratio(c.kanji_percent)}"></div>
                    </div>
                  {/if}
                </li>
              {/each}
            </ul>
            <p class="muted small foot">Chữ Hán tính theo cấp dễ nhất của các từ chứa chữ. Chữ Hán vững: {data.kanji_solid}.{#if !data.grammar_available} Chưa có mẫu ngữ pháp trong kho nên phần ngữ pháp để trống.{/if}</p>
          </section>
        </div>

        <div class="stack-lg">
          <section>
            <div class="row between sub-head">
              <h3>Lỗ hổng</h3>
              {#if data.gaps.length}<span class="badge warn">{data.gaps.length}</span>{/if}
            </div>
            {#if data.gaps.length}
              <ul class="list gaps">
                {#each data.gaps.slice(0, 10) as g (g.item_id)}
                  <li>
                    <span class="ja word">{g.text}</span>
                    <span class="muted small">
                      {g.level ? `N${g.level}` : ''} · {g.source === 'placement' ? 'bài dò đầu vào' : 'câu dò'} ·
                      {g.status === 'learning' ? 'đang lấp' : 'chưa học'}
                    </span>
                  </li>
                {/each}
              </ul>
              {#if data.gaps.length > 10}<p class="muted small foot">…và {data.gaps.length - 10} mục nữa.</p>{/if}
            {:else}
              <p class="muted small">Chưa có lỗ hổng. Mục trả lời sai trong bài dò và câu dò sẽ hiện ở đây.</p>
            {/if}
          </section>

          {#if data.blocked.length}
            <section>
              <h3>Chưa học được vì thiếu mẫu cần biết trước</h3>
              <ul class="list">
                {#each data.blocked.slice(0, 8) as b (b.item_id)}
                  <li>
                    <span class="ja">{patternName(b.pattern, b.label_vi)}</span>
                    <span class="muted small">cần trước: {b.missing.join(', ')}</span>
                  </li>
                {/each}
              </ul>
            </section>
          {/if}

          <section>
            <h3>Các bản lộ trình</h3>
            <ol class="ver">
              {#each data.versions.slice(0, 3) as v, i (v.id)}
                <li>
                  <div class="row between">
                    <strong>{i === 0 ? 'Hiện hành' : when(v.created_at)}</strong>
                    {#if i === 0}<span class="muted small">{when(v.created_at)}</span>{/if}
                  </div>
                  <div class="small">{v.goal_label} · {v.minutes_per_day} phút/ngày{v.eta ? ` · lúc lập bản dự kiến ${fullDay(v.eta)}` : ''}</div>
                  <div class="muted small">Lý do: {v.reason}</div>
                </li>
              {/each}
            </ol>
            {#if data.versions.length > 3}
              <details class="how">
                <summary>Xem thêm {data.versions.length - 3} bản trước</summary>
                <ol class="ver">
                  {#each data.versions.slice(3) as v (v.id)}
                    <li>
                      <strong>{when(v.created_at)}</strong>
                      <div class="small">{v.goal_label} · {v.minutes_per_day} phút/ngày{v.eta ? ` · lúc lập bản dự kiến ${fullDay(v.eta)}` : ''}</div>
                      <div class="muted small">Lý do: {v.reason}</div>
                    </li>
                  {/each}
                </ol>
              </details>
            {/if}
            <p class="muted small foot">Mỗi lần đổi mục tiêu hoặc thời gian học có một bản mới; bản trước vẫn ở đây. Ngày dự kiến của mỗi bản là con số chụp lúc lập bản; ngày dự kiến ở đầu màn là dự báo tính lại theo việc học tới hôm nay, nên hai ngày có thể khác nhau.</p>
          </section>
        </div>
      </div>
                  </div>
        {/if}
      </details>
    {:else}
      <!-- Mô phỏng: chỉ xem thử, không tự đổi mục tiêu. -->
      {#if sim && simPick}
        <section id="minutes-sim" class="card sim {rv}" aria-label="Thử số phút học mỗi ngày">
          <h2>{data.goal.exam_date ? 'Sếp có kịp đến ngày thi không?' : 'Sếp học xong khi nào?'}</h2>
          <p class="muted small lead-s">Chọn số phút học mỗi ngày để xem ngày dự kiến đổi ra sao. Chỉ để xem thử, mục tiêu của sếp không đổi.</p>
          <Segmented
            label="Số phút học mỗi ngày"
            options={simOptions}
            value={simPick.minutes}
            onchange={(v) => (simMinutes = v)}
            minItem={64}
          />
          <div class="sim-out" aria-live="polite">
            {#if simPick.date}
              <div>
                <p class="eyebrow">Dự kiến hoàn thành phạm vi học và củng cố</p>
                <p class="num-xl sim-date" class:late={verdict.tone === 'late'}>{fullDay(simPick.date)}</p>
              </div>
              {#if verdict.text}<p class="verdict {verdict.tone}">{verdict.text}</p>{/if}
              <p class="muted small">
                Học hết {fullDay(simPick.intro_done)}, cộng khoảng {data.eta.solid_lag_days} ngày đệm để củng cố.
                Mỗi ngày chừng {simPick.per_day} mục mới ({simPick.words} từ · {simPick.grammar} mẫu · {simPick.kanji} chữ Hán).
              </p>
              <p class="faint small">Đây là ước tính từ nhịp học mới, lịch ôn mô phỏng và khoảng đệm, không khẳng định sếp sẽ vững hết vào ngày đó, cũng không phải ngày chắc chắn đỗ (app chưa đo kỹ năng làm đề thi, chưa có phần nghe).</p>
            {:else}
              <p class="eta-none">Chưa ước được</p>
              <p class="muted small">Với {simPick.minutes} phút mỗi ngày, có loại mục chưa có chỗ nào trong ngày nên chưa tính được ngày học hết.</p>
            {/if}
            {#if simPick.current}
              <p class="faint small">Đây là số phút trong mục tiêu hiện tại.</p>
            {:else}
              <a class="btn link sm change" href="#/onboarding">Đổi số phút mỗi ngày</a>
            {/if}
          </div>
        </section>
      {/if}

      <ForecastPanel parts={['sim']} onchanged={load} />
    {/if}
  </div>

  {#if sheetOpen && viewing && !wide}
    <div class="sheet-wrap">
      <button class="backdrop" type="button" aria-label="Đóng chi tiết" onclick={() => (sheetOpen = false)}></button>
      <div class="sheet" role="dialog" aria-modal="true" aria-label={viewing.node.label}>
        <span class="grip" aria-hidden="true"></span>
        <button class="btn sm soft close" type="button" onclick={() => (sheetOpen = false)}>Đóng</button>
        <PathNodeDetail node={viewing.node} chapter={viewing.chapter} perDay={data.pace.per_day} />
      </div>
    </div>
  {/if}
{/if}

<style>
  /* ---- Ba tab ---- */
  .tabs {
    position: sticky;
    top: calc(var(--topbar-h) + 8px);
    z-index: 5;
  }
  .tab-title {
    margin: 0 0 12px;
  }
  .coach-line {
    margin: 12px 0 0;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--theme-soft);
  }
  .to-strategy {
    margin-top: 4px;
    padding: 0;
    color: var(--theme);
    font-weight: 600;
  }
  .fc-plain {
    margin: 12px 0 0;
  }
  .deep {
    margin-top: 14px;
  }
  /* Ô lưới không co hẹp hơn nội dung: bảng/chuỗi dài tự xuống dòng thay vì đẩy trang. */
  .stack-lg > :global(*),
  .stack > :global(*) {
    min-width: 0;
  }

  .head-row {
    margin-bottom: 12px;
  }
  .head-row h2 {
    margin: 0;
  }
  .foot {
    margin: 12px 0 0;
  }

  /* ---- Chiến lược đến ngày thi ---- */
  .strategy {
    margin-top: 16px;
    padding-top: 14px;
    border-top: 1px solid var(--line);
  }
  .strategy .eyebrow {
    margin: 0 0 8px;
  }
  .strat-nums {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: 10px 24px;
  }
  .strat-nums > div {
    display: grid;
    gap: 2px;
  }
  .strat-nums .late {
    color: var(--warn);
  }
  .strat-remark {
    margin: 10px 0 4px;
  }
  .units-note {
    margin: -4px 0 12px;
  }

  /* ---- Khối đầu hành trình ---- */
  .hero {
    background: linear-gradient(135deg, color-mix(in srgb, var(--theme) 10%, #fff), var(--card) 62%);
  }
  .hero-grid {
    display: grid;
    gap: 22px;
  }
  .path {
    color: var(--theme);
  }
  .head h1 {
    margin: 0;
    font-size: clamp(1.75rem, 6.4vw, 2.5rem);
    font-weight: 750;
    line-height: 1.12;
    letter-spacing: -0.03em;
    text-wrap: balance;
  }
  .method-chip {
    margin: 8px 0 0;
  }
  .meta {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 8px;
    margin: 10px 0 0;
    font-size: var(--fs-md);
    color: var(--muted);
  }
  .exam-left {
    color: var(--theme-ink);
  }
  .exam-left.past {
    color: var(--muted);
  }
  .exam-date {
    margin: 4px 0 0;
  }
  .skipped {
    margin: 8px 0 0;
  }
  .cover {
    display: grid;
    gap: 6px;
    margin-top: 18px;
    max-width: 380px;
  }
  .change {
    margin-top: 6px;
    margin-left: -8px;
  }
  .hero > .notice {
    margin: 16px 0 0;
  }
  .late-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 4px 12px;
  }
  .late-line .btn.link {
    min-height: 32px;
    padding: 0;
    color: var(--theme);
    font-weight: 600;
  }
  .head .ms {
    margin-top: 16px;
  }

  /* Ô «chặng đang ở» / «bước tiếp theo»: nổi trên nền bạc hà. */
  .stage-panel {
    display: grid;
    gap: 10px;
    align-content: start;
    padding: 18px;
    border-radius: var(--radius);
    background: var(--card);
    border: 1px solid var(--line);
    box-shadow: var(--shadow-sm);
  }
  .stage-panel > * {
    margin: 0;
  }
  .stage-panel h2 {
    font-size: var(--fs-xl);
    line-height: 1.25;
  }
  .stage-panel .eyebrow {
    color: var(--theme);
  }
  .pct-row {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 10px;
  }
  .pct-row .num-xl {
    color: var(--theme);
  }
  .counts {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 14px;
  }
  .stage-panel .btn.block {
    margin-top: 6px;
    font-size: var(--fs-md);
    padding: 0 16px;
  }
  @media (max-width: 479.98px) {
    .dotsep {
      display: none;
    }
    .meta {
      flex-direction: column;
      gap: 2px;
    }
  }
  .next-step p.muted {
    line-height: 1.55;
  }
  .fine {
    line-height: 1.45;
  }

  /* Cột mốc gần nhất trong ô chặng. */
  .ms {
    display: grid;
    grid-template-columns: 34px minmax(0, 1fr);
    gap: 12px;
    align-items: start;
    padding: 12px;
    border-radius: var(--radius-sm);
    background: var(--theme-soft);
  }
  .ms > div {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .ms .eyebrow {
    margin: 0;
  }
  .ms strong {
    line-height: 1.35;
  }
  .ms-ico {
    display: grid;
    place-items: center;
    width: 34px;
    height: 34px;
    border-radius: 10px;
    background: var(--theme);
    color: #fff;
  }

  @media (min-width: 768px) {
    .hero-grid {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      gap: 36px;
      align-items: center;
    }
    .stage-panel {
      padding: 22px;
    }
    .head h1 {
      font-size: 2.5rem;
    }
  }

  /* ---- Khởi đầu: chưa có mục tiêu ---- */
  .start {
    display: grid;
    justify-items: start;
    gap: 14px;
    padding: 24px;
  }
  .start > * {
    margin: 0;
  }
  .start-title {
    font-size: clamp(1.5rem, 5.5vw, 2rem);
    letter-spacing: -0.02em;
    text-wrap: balance;
  }
  .lead {
    max-width: 52ch;
  }
  @media (min-width: 768px) {
    .start {
      padding: 36px;
    }
  }

  /* Ba bước khảo sát nhỏ. */
  .mini-steps {
    display: flex;
    flex-wrap: wrap;
    gap: 8px 18px;
    list-style: none;
    margin: 18px 0 0;
    padding: 0;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--faint);
  }
  .start .mini-steps {
    margin: 4px 0 6px;
  }
  .mini-steps li {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .mini-steps .n {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    border: 2px solid var(--line-strong);
    background: var(--card);
    font-size: var(--fs-xs);
  }
  .mini-steps li.on {
    color: var(--theme-ink);
  }
  .mini-steps li.on .n {
    border-color: var(--theme);
    color: var(--theme);
  }
  .mini-steps li.done {
    color: var(--muted);
  }
  .mini-steps li.done .n {
    background: var(--theme);
    border-color: var(--theme);
    color: #fff;
  }

  /* Điều sếp nhận được sau bài dò. */
  .gains {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 14px;
  }
  .gains li {
    display: grid;
    grid-template-columns: 30px minmax(0, 1fr);
    gap: 12px;
    align-items: start;
  }
  .gains li > div {
    display: grid;
    gap: 1px;
  }
  .g-ico {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 50%;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-size: var(--fs-sm);
    font-weight: 700;
  }

  /* ---- Đề xuất chờ duyệt ---- */
  .review-card {
    border-color: color-mix(in srgb, var(--warn) 35%, var(--line));
    background: linear-gradient(180deg, var(--warn-soft), var(--card) 90px);
  }
  .review p {
    margin: 0 0 6px;
  }
  .review .actions {
    margin-top: 10px;
  }

  /* ---- Bài kế tiếp ---- */
  .quota {
    margin: 4px 0 0;
  }
  .word {
    font-size: var(--fs-lg);
    font-weight: 600;
  }
  .tags {
    gap: 6px;
  }
  .day {
    min-width: 54px;
    text-align: right;
  }
  .why summary {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-height: 36px;
    cursor: pointer;
    list-style: none;
  }
  .why summary::-webkit-details-marker {
    display: none;
  }
  .why p {
    margin: 6px 0 0;
  }

  /* ---- Tầng hai ---- */
  .more {
    padding: 0;
    background: var(--surface-2);
    box-shadow: none;
  }
  .more > summary {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 60px;
    padding: 12px 18px;
    cursor: pointer;
    list-style: none;
  }
  .more > summary::-webkit-details-marker {
    display: none;
  }
  .more > summary > span:first-child {
    flex: 1;
    display: grid;
    gap: 1px;
    min-width: 0;
  }
  .more > summary strong {
    font-size: var(--fs-md);
  }
  .chev {
    flex: none;
    color: var(--muted);
    transition: transform var(--dur) var(--ease);
  }
  .more[open] > summary .chev {
    transform: rotate(180deg);
  }
  .more-grid {
    display: grid;
    gap: 24px;
    padding: 18px 18px 20px;
    border-top: 1px solid var(--line);
  }
  @media (min-width: 768px) {
    .more > summary {
      padding: 14px 22px;
    }
    .more-grid {
      padding: 20px 22px 24px;
    }
  }
  @media (min-width: 1024px) {
    .more-grid {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
      gap: 36px;
      align-items: start;
    }
  }
  .more h3 {
    margin: 0 0 10px;
    font-size: var(--fs-md);
  }
  .sub-head {
    margin-bottom: 10px;
  }
  .sub-head h3 {
    margin: 0;
  }
  .eta-date {
    margin: 0 0 4px;
    color: var(--theme);
  }
  .eta-none {
    margin: 0 0 4px;
    font-size: var(--fs-xl);
    font-weight: 700;
    color: var(--muted);
  }
  .warn-line {
    margin: 12px 0 0;
  }
  .how {
    margin-top: 12px;
  }
  .how summary {
    cursor: pointer;
    min-height: 32px;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--muted);
  }
  .how p {
    margin: 6px 0 0;
  }
  .gaps li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 2px 12px;
  }
  .cov {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 16px;
  }
  .cov li {
    display: grid;
    gap: 8px;
  }
  .cov-row {
    display: grid;
    gap: 4px;
  }
  .ver {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 14px;
  }
  .ver li {
    display: grid;
    gap: 1px;
    padding-left: 12px;
    border-left: 2px solid var(--line);
  }
  .ver li:first-child {
    border-left-color: var(--theme);
  }
  .how .ver {
    margin-top: 12px;
  }

  /* ---- Đường đi ---- */
  .path-grid {
    display: grid;
    gap: 20px;
    align-items: start;
  }
  .path-card {
    padding: 16px;
  }
  .side {
    display: grid;
    gap: 16px;
    min-width: 0;
  }
  /* Màn hẹp: chi tiết nút nằm ở tấm trượt, không chiếm chỗ. */
  .detail-card {
    display: none;
  }
  @media (min-width: 1024px) {
    .path-grid {
      grid-template-columns: minmax(0, 1.25fr) minmax(320px, 1fr);
      gap: 24px;
    }
    .detail-card {
      display: block;
    }
    .path-card {
      padding: 20px 24px;
    }
  }
  .goal-end {
    display: grid;
    grid-template-columns: 38px minmax(0, 1fr);
    gap: 12px;
    align-items: center;
    max-width: 440px;
    margin: 14px auto 0;
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--theme-soft);
    border: 1px solid color-mix(in srgb, var(--theme) 22%, var(--line));
  }
  .goal-end > div {
    display: grid;
    gap: 1px;
    min-width: 0;
  }
  .goal-end .eyebrow {
    margin: 0;
    color: var(--theme);
  }
  .flag-ico {
    display: grid;
    place-items: center;
    width: 38px;
    height: 38px;
    border-radius: 12px;
    background: var(--theme);
    color: #fff;
  }

  /* Dự báo gọn trong cột bên. */
  .forecast-mini > * {
    margin: 0;
  }
  .forecast-mini {
    display: grid;
    gap: 6px;
  }
  .fc-line {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 8px;
    font-size: var(--fs-lg);
    font-variant-numeric: tabular-nums;
  }
  .fc-line strong {
    color: var(--theme-ink);
  }

  /* ---- Bảng «nếu học N phút» ---- */
  .sim {
    display: grid;
    gap: 14px;
    align-content: start;
  }
  .sim > * {
    margin: 0;
  }
  .lead-s {
    line-height: 1.5;
  }
  .sim-out {
    display: grid;
    gap: 10px;
    padding: 14px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .sim-out > * {
    margin: 0;
  }
  .sim-date {
    color: var(--theme);
  }
  .sim-date.late {
    color: var(--warn);
  }
  .verdict {
    justify-self: start;
    padding: 4px 12px;
    border-radius: 999px;
    font-size: var(--fs-sm);
    font-weight: 700;
    background: var(--surface-2);
    color: var(--muted);
  }
  .verdict.early {
    background: var(--theme-soft);
    color: var(--theme-ink);
  }
  .verdict.late {
    background: var(--warn-soft);
    color: var(--warn);
  }
  .sim .change {
    justify-self: start;
    margin: 0 0 0 -8px;
  }
  .sim-out > .eta-none {
    margin: 0;
  }

  /* ---- Tấm trượt chi tiết nút (điện thoại) ---- */
  .sheet-wrap {
    position: fixed;
    inset: 0;
    z-index: 70;
    display: grid;
    align-items: end;
  }
  .backdrop {
    position: absolute;
    inset: 0;
    border: 0;
    background: rgba(20, 43, 37, 0.42);
    animation: lg-fade var(--dur) var(--ease) backwards;
    cursor: pointer;
  }
  .sheet {
    position: relative;
    max-height: 86dvh;
    overflow-y: auto;
    padding: 22px 18px calc(22px + env(safe-area-inset-bottom, 0px));
    border-radius: 22px 22px 0 0;
    background: var(--card);
    box-shadow: var(--shadow-lg);
    animation: sheet-up var(--dur-slow) var(--ease-out) backwards;
  }
  .grip {
    position: absolute;
    left: 50%;
    top: 8px;
    width: 40px;
    height: 4px;
    margin-left: -20px;
    border-radius: 2px;
    background: var(--line-strong);
  }
  .close {
    display: block;
    margin: -8px -4px 6px auto;
  }
  @keyframes sheet-up {
    from {
      transform: translateY(40px);
      opacity: 0;
    }
  }
</style>

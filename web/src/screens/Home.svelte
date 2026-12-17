<script>
  /**
   * Màn Hôm nay: trả lời «giờ mình nên làm gì?» trong một cái nhìn.
   * Hero = thẻ Lingora Coach khi brief có lời (AI hoặc luật, kể cả lúc ngắt codex-server vì lời luật do code soạn;
   * chỉ lời AI mới có nhãn «Lingora Coach soạn»); không có brief, brief chưa có lời hoặc thiếu dữ liệu thì giữ hero Lingora Quick
   * (một nút «Bắt đầu»; xong buổi 5 phút thì nút chuyển sang việc kế tiếp). Coach chỉ đọc kết quả đã lưu, không gọi AI ở đây.
   * Dưới hero: kế hoạch hôm nay (danh sách việc, số thẻ và số mục mới theo loại, số phút đã học),
   * «Tiếp nối từ buổi trước» khi buổi gần nhất có mục cần củng cố, mục tiêu + lời nhắc làm bài dò nếu
   * lộ trình chưa chốt. Chữ Hán gợi ý và tra chữ nằm ở «Bài học».
   */
  import { patternParts } from '../grammar-view.js';
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import OriginBadge from '../components/OriginBadge.svelte';
  import CoachOrb from '../components/CoachOrb.svelte';
  import ScienceIndicator from '../components/ScienceIndicator.svelte';
  import RadarNotice from '../components/RadarNotice.svelte';
  import ForecastChange from '../components/ForecastChange.svelte';
  import { actionLabel, briefHero, heroDateLine, heroEvidence, heroLayers, orbState, previousOf } from '../coach-state.js';
  import { localToday, surveyUnfinished } from '../onboarding.js';
  import { followupOf, goalLine, heroMethod, heroOf, newBlock, planHint, planProgress, planRows, reasonsOf, studyLine } from '../home-view.js';
  import { curriculumOf } from '../lesson-intro.js';
  import { href } from '../router.js';
  import { flashFresh, onAiDone } from '../ai-watch.js';

  // Số liệu lần trước (nếu có) hiện ngay, rồi vẫn tải bản mới; chưa có gì thì hiện khung chờ.
  const cached = {
    summary: peek('/summary') ?? null,
    today: peek('/today') ?? null,
    goal: peek('/goal') ?? null,
    brief: peek('/coach/brief') ?? null,
    proposals: peek('/coach/proposals') ?? null,
  };
  let summary = $state(cached.summary);
  let today = $state(cached.today);
  let goalMeta = $state(cached.goal);
  // Coach: mọi lệnh chỉ đọc kết quả đã lưu. Máy chủ chưa có (404) hay lỗi thì coi như chưa có Coach.
  let brief = $state(cached.brief);
  let proposals = $state(cached.proposals);
  let coachInsights = $state(peek('/coach/insights?limit=20') ?? null);
  let coachJobs = $state(peek('/ai/jobs') ?? null);
  let briefSettled = $state(cached.brief !== null);
  let error = $state('');
  let extraBusy = $state(false);
  let extraNote = $state('');

  // Có số cũ thì không chạy lại hiệu ứng hiện ra khi số mới về.
  const cachedToday = cached.today !== null;

  // /today chọn bài mới của ngày (và xếp lời chào đầu ngày của Coach), nên thẻ Coach đọc sau nó để
  // đếm đúng số mục mới.
  let todayLoad = Promise.resolve();

  onMount(async () => {
    // Các lệnh tải song song; mục tiêu và tổng quan kho không bắt buộc nên lỗi bị bỏ qua.
    const tp = api.today();
    todayLoad = tp.catch(() => {});
    const [t, s, g] = await Promise.allSettled([tp, api.summary(), api.goal()]);
    if (t.status === 'fulfilled') today = t.value;
    else error = t.reason.message;
    if (s.status === 'fulfilled') summary = s.value;
    if (g.status === 'fulfilled') goalMeta = g.value;
  });

  async function loadCoach() {
    const [b, p, i, j] = await Promise.allSettled([api.coachBrief(), api.coachProposals(), api.coachInsights(5), api.aiJobs('')]);
    brief = b.status === 'fulfilled' ? b.value : null;
    proposals = p.status === 'fulfilled' ? p.value : null;
    if (i.status === 'fulfilled') coachInsights = i.value;
    if (j.status === 'fulfilled') coachJobs = j.value;
    briefSettled = true;
  }

  onMount(async () => {
    await todayLoad;
    await loadCoach();
  });

  // Coach soạn xong ở nền: tải lại lời Coach và kế hoạch (dữ liệu đã lưu), phần đổi nháy nhẹ.
  onMount(() =>
    onAiDone(async () => {
      const before = JSON.stringify([brief?.title, brief?.layers, today?.picks?.map((p) => p.meaning)]);
      const [t] = await Promise.allSettled([api.today()]);
      if (t.status === 'fulfilled') today = t.value;
      await loadCoach();
      if (JSON.stringify([brief?.title, brief?.layers, today?.picks?.map((p) => p.meaning)]) !== before) flashFresh();
    }),
  );

  // «Học thêm»: thêm một lô thẻ mới cho hôm nay; ngày dự kiến đạt mục tiêu tính lại ở màn lộ trình.
  async function learnMore() {
    extraBusy = true;
    extraNote = '';
    try {
      const r = await api.planExtra();
      extraNote = r.message || (r.added > 0 ? `Đã thêm ${r.added} mục để học trước hôm nay.` : 'Hiện chưa có thêm mục mới phù hợp.');
      const [t, s] = await Promise.allSettled([api.today(), api.summary()]);
      if (t.status === 'fulfilled') today = t.value;
      else error = t.reason.message;
      if (s.status === 'fulfilled') summary = s.value;
      else extraNote = s.reason.message;
    } catch (e) {
      extraNote = e.message;
    } finally {
      extraBusy = false;
    }
  }

  const coachHero = $derived(briefHero(brief));
  const heroChips = $derived(heroEvidence(coachHero));
  const layers = $derived(heroLayers(coachHero));
  const prev = $derived(previousOf(brief));
  const reasons = $derived(reasonsOf(today));
  const curriculum = $derived(curriculumOf(today));
  // Icon đầu nhóm của «Giáo trình hôm nay» (nét 24×24, vẽ tay như thanh tab).
  const CUR_ICONS = {
    grammar: 'M4 4h6v6H4zM14 3h5v5h-5zM4 14h6v6H4zM14 14h6v6h-6z',
    kanji: 'M3 5h8M7 3v2M4.5 9c1.4 2.6 3.6 4.2 6 5M9.5 5c-.6 4-2.6 7.3-6 9.5M13 21l4-9 4 9M14.4 18h5.2',
    word: 'M12 6.5C10 5 7 4.5 3.5 5v13.5C7 18 10 18.5 12 20c2-1.5 5-2 8.5-1.5V5C17 4.5 14 5 12 6.5zM12 6.5V20',
  };
  const lessonBlock = $derived(newBlock(today));
  const orb = $derived(orbState(brief, coachJobs, coachInsights, proposals));
  const pendingProposal = $derived((proposals?.pending ?? [])[0] ?? null);
  const goal = $derived(goalMeta?.goal ?? null);
  const surveyOpen = $derived(surveyUnfinished(today));
  const hero = $derived(today ? heroOf(today, goal) : null);
  // Nút của thẻ Coach: ngày có giáo trình thì đúng nút «Bắt đầu bài học hôm nay · khoảng N phút» của
  // hero bài học (kèm lối ôn nhanh 5 phút), không thì nút máy chủ gửi theo trạng thái lúc đọc.
  const coachGo = $derived(
    hero?.key === 'lesson'
      ? { href: hero.primary.href, label: hero.primary.label }
      : coachHero?.action?.href
        ? { href: coachHero.action.href, label: actionLabel(coachHero.action) }
        : null,
  );
  const coachAlt = $derived(hero?.key === 'lesson' ? hero.secondary : null);
  const rows = $derived(planRows(today));
  const progress = $derived(planProgress(today));
  const requiredRows = $derived(rows.filter((r) => !r.optional || r.done));
  const optionalRows = $derived(rows.filter((r) => r.optional && !r.done));
  const hint = $derived(planHint(today));
  const study = $derived(studyLine(today));
  const follow = $derived(followupOf(brief));
  const line = $derived(goalLine(goal, localToday()));
  // Chỉ mời «Học thêm» khi đã có lộ trình và phần bắt buộc lúc này đã xong hết: lúc đó mới là việc
  // ngoài kế hoạch (đạt mục tiêu rồi mà thẻ đến hạn mới phát sinh thì ôn trước).
  const canExtra = $derived(Boolean(today?.has_goal && !today?.survey_pending && (today?.plan_done ?? today?.levels?.goal)));

  const dateLabel = (() => {
    const s = new Intl.DateTimeFormat('vi-VN', { weekday: 'long', day: 'numeric', month: 'numeric' }).format(new Date());
    return s.charAt(0).toUpperCase() + s.slice(1);
  })();
</script>

{#if error}
  <p class="error">{error}</p>
{/if}

<!-- Hero: thẻ Lingora Coach khi brief có lời; còn lại Lingora Quick. Đúng một nút chính. -->
{#if coachHero}
  <section class="coach-hero card" class:reveal={cached.brief === null} aria-labelledby="coach-title" data-ai-fresh>
    <div class="ch-top">
      <a class="ch-orb" href="#/ai" aria-label="Mở {brand.features.coach}"><CoachOrb state={orb} size={40} /></a>
      <div class="ch-id">
        <span class="ch-brand">{brand.features.coach}</span>
        <span class="ch-date">{heroDateLine(dateLabel, coachHero)}</span>
      </div>
    </div>
    <h1 id="coach-title">{coachHero.title}</h1>
    <!-- Ba lớp: nhận định và chiến lược (AI viết thì có nhãn), số liệu trực tiếp do app tính lúc đọc. -->
    {#each layers as l (l.key)}
      <p class="ch-msg" class:ch-live={l.key === 'live'}>{l.text}{#if l.badge} <OriginBadge origin="ai" />{/if}</p>
    {/each}
    {#if heroChips.length}
      <ul class="ch-ev" aria-label="Căn cứ">
        {#each heroChips as e (e.label + e.value)}
          <li><span class="muted">{e.label}</span> <strong>{e.value}</strong></li>
        {/each}
      </ul>
    {/if}
    {#if coachGo}
      <a class="btn primary ch-go" href={coachGo.href}>
        <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
          <path d="M8 5.5v13l11-6.5z" fill="currentColor" stroke="currentColor" stroke-width="2" stroke-linejoin="round" />
        </svg>
        <span>{coachGo.label}</span>
      </a>
      {#if coachAlt}<a class="ch-alt" href={coachAlt.href}>{coachAlt.label} ›</a>{/if}
    {/if}
  </section>
{:else if hero && briefSettled}
  <section class="hero" class:reveal={!cachedToday} aria-labelledby="hero-title">
    <div class="hero-top">
      <span class="hero-brand">{hero.brand ?? brand.features.quick}</span>
      <span class="hero-date">{dateLabel}</span>
    </div>
    <h1 id="hero-title">{hero.title}</h1>
    <p class="hero-sub">{hero.sub}</p>
    <div class="hero-actions">
      <a class="start" href={hero.primary.href} title={hero.brand ?? brand.features.quick}>
        <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
          <path d="M8 5.5v13l11-6.5z" fill="currentColor" stroke="currentColor" stroke-width="2" stroke-linejoin="round" />
        </svg>
        <span>{hero.primary.label}</span>
      </a>
      {#if hero.secondary}
        <a class="hero-link" href={hero.secondary.href}>{hero.secondary.label}</a>
      {/if}
    </div>
    {#if hero.meta}<p class="hero-meta">{hero.meta}</p>{/if}
    {#if heroMethod(hero)}<div class="hero-method"><ScienceIndicator id={heroMethod(hero)} situation="today_plan" tone="dark" /></div>{/if}
  </section>
{:else if !error && !(hero && briefSettled)}
  <div class="hero hero-sk" aria-hidden="true">
    <div class="skeleton" style="height: 14px; width: 30%; opacity: 0.5"></div>
    <div class="skeleton" style="height: 34px; width: 65%; margin-top: 16px; opacity: 0.5"></div>
    <div class="skeleton" style="height: 16px; width: 85%; margin-top: 12px; opacity: 0.5"></div>
    <div class="skeleton" style="height: 60px; width: 100%; max-width: 260px; margin-top: 22px; border-radius: 16px; opacity: 0.5"></div>
  </div>
{/if}

<div class="layout-main-side home">
  <div class="stack-lg">
    {#if today}
      {#each today.warnings as w (w)}
        <p class="notice" class:reveal={!cachedToday}>{w}</p>
      {/each}
      <!-- Living Roadmap: chỉ một câu khi ngày dự kiến đổi đáng kể; chi tiết ở màn Lộ trình. -->
      {#if today.forecast_change}<ForecastChange change={today.forecast_change} compact />{/if}
    {/if}

    {#if summary && summary.n5_common_total === 0}
      <p class="notice small">Kho chưa có từ N5. Xem trang <a href="#/sources">Nguồn dữ liệu</a> để biết dữ liệu gốc đã nạp chưa.</p>
    {/if}

    <!-- Giáo trình hôm nay: kiến thức mới cụ thể của buổi học (máy chủ đã chọn), xem trước được. -->
    {#if curriculum}
      <section class="card curriculum" class:reveal={!cachedToday} style="--i: 1" aria-label="Giáo trình hôm nay" data-ai-fresh>
        <div class="section-head first">
          <h2>Giáo trình hôm nay</h2>
          <span class="muted small">{curriculum.total} kiến thức mới</span>
        </div>
        <!-- Mục tiêu hôm nay (C3): điểm giảng của kế hoạch dạy có mục mới hôm nay, không phải mục tiêu cả Unit. -->
        {#if curriculum.focus}
          <div class="focus" aria-label="Mục tiêu hôm nay">
            <p class="eyebrow">Mục tiêu hôm nay</p>
            {#each curriculum.focus.lines as f (f.text)}
              <p class="focus-line">{#if f.title}<strong>{f.title}.</strong> {/if}{f.text}</p>
            {/each}
            {#if curriculum.focus.unit}<p class="muted small focus-unit">Thuộc Unit “{curriculum.focus.unit}”</p>{/if}
          </div>
        {/if}
        {#each curriculum.groups as g (g.kind)}
          <div class="cur-group">
            <h3 class="cur-head">
              <svg class="cur-icon" viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d={CUR_ICONS[g.kind]} /></svg>
              {g.heading}
            </h3>
            {#if g.kind === 'grammar'}
              <ul class="cur-grammar">
                {#each g.items as it (it.item_id)}
                  <li>
                    <a href={href('grammar', String(it.item_id))}>
                      <span class="ja cur-pattern">{it.main}</span>
                      {#if it.short}<span class="cur-gloss">{it.short}</span>{/if}
                    </a>
                  </li>
                {/each}
              </ul>
            {:else if g.kind === 'kanji'}
              <ul class="cur-tiles">
                {#each g.items as it (it.item_id)}
                  <li>
                    <a class="cur-tile" href={href('kanji', it.text)}>
                      <span class="ja cur-glyph">{it.text}</span>
                      {#if it.reading}<span class="cur-hv">{it.reading}</span>{/if}
                      {#if it.short}<span class="cur-gloss">{it.short}</span>{/if}
                    </a>
                  </li>
                {/each}
              </ul>
            {:else}
              <ul class="cur-words">
                {#each g.items as it (it.item_id)}
                  <li>
                    <span class="cur-word"><span class="ja cur-written">{it.text}</span>{#if it.reading}<span class="ja muted">{it.reading}</span>{/if}</span>
                    {#if it.short}<span class="cur-gloss">{it.short}</span>{/if}
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        {/each}
        <p class="muted small cur-foot">Trong buổi học em giới thiệu từng mục trước khi hỏi. Chạm chữ Hán hoặc mẫu ngữ pháp để xem trước.</p>
        {#if lessonBlock && hero?.key !== 'lesson'}
          <a class="btn soft block" href={lessonBlock.link || '#/review'}>Bắt đầu bài học hôm nay</a>
        {/if}
      </section>
    {/if}

    <!-- Kế hoạch hôm nay: danh sách việc ngắn, số thẻ thật từ máy chủ. -->
    {#if today}
      <section class="card plan" class:reveal={!cachedToday} style="--i: 2" aria-label="Kế hoạch hôm nay">
        <div class="section-head first">
          <h2>Kế hoạch hôm nay</h2>
          {#if progress.total}<span class="muted small">Phần bắt buộc {progress.done}/{progress.total}</span>{/if}
        </div>
        {#if study}
          <div class="study" aria-label="Thời gian học hôm nay">
            <span class="small"><strong>{study.text}</strong>{#if study.note}<span class="muted"> · {study.note}</span>{/if}</span>
            {#if study.pct !== null}
              <span class="bar progress" style="--p: {study.pct}" aria-hidden="true"></span>
            {/if}
          </div>
        {/if}
        <ul class="blocks">
          {#each requiredRows as r (r.key)}
            <li>
              <a class="row-link" class:done={r.done} href={r.href}>
                <span class="tick" aria-hidden="true">{#if r.done}✓{/if}</span>
                <span class="block-text">
                  <span class="title">{r.title}</span>
                  <span class="muted small">{r.meta}</span>
                </span>
                <span class="chev" aria-hidden="true">›</span>
              </a>
            </li>
          {/each}
        </ul>
        {#if optionalRows.length}
          <p class="optional-head muted small">Học thêm · không bắt buộc</p>
          <ul class="blocks">
            {#each optionalRows as r (r.key)}
              <li>
                <a class="row-link" href={r.href}>
                  <span class="tick" aria-hidden="true"></span>
                  <span class="block-text">
                    <span class="title">{r.title}</span>
                    <span class="muted small">{r.meta.replace(' · không bắt buộc', '')}</span>
                  </span>
                  <span class="chev" aria-hidden="true">›</span>
                </a>
              </li>
            {/each}
          </ul>
        {/if}
        {#if hint || canExtra}
          <div class="plan-foot">
            {#if hint}<span class="muted small">{hint}</span>{/if}
            {#if canExtra}
              <button class="btn sm soft" type="button" disabled={extraBusy} onclick={learnMore}>Học trước bài ngày mai</button>
            {/if}
          </div>
        {/if}
        {#if extraNote}<p class="muted small note" role="status">{extraNote}</p>{/if}
        <!-- Lý do ba tầng: câu tóm tắt luôn thấy, các dòng lý do khi mở, chi tiết điểm từng bài khi mở thêm. -->
        {#if reasons.summary}<p class="muted small why-sum">{reasons.summary}</p>{/if}
        {#if reasons.lines.length || reasons.picks.length}
          <details class="why">
            <summary>Vì sao hôm nay học những bài này</summary>
            <ul class="reasons">
              {#each reasons.lines as w (w)}<li>{w}</li>{/each}
            </ul>
            {#if reasons.picks.length}
              <ul class="list picks">
                {#each reasons.picks as p (p.item_id)}
                  {@const pp = patternParts(p.text)}
                  <li>
                    <span class="pick-head">
                      <span class="ja pick-text">{pp.main}</span>{#if pp.note}<span class="pick-note">{pp.note}</span>{/if}
                      {#if p.reading}<span class="ja pick-reading">{p.reading}</span>{/if}
                      {#if p.meaning}<span class="pick-meaning">{p.meaning}</span>{/if}
                    </span>
                    <span class="muted small">{p.reason}</span>
                    {#if p.parts.length}
                      <details class="score">
                        <summary class="small">Chi tiết điểm</summary>
                        <ul class="score-parts small">
                          {#each p.parts as s (s.label)}
                            <li><span>{s.label}</span><span class="muted">+{s.points}</span></li>
                          {/each}
                          <li class="score-total"><span>Tổng</span><span>{p.total}</span></li>
                        </ul>
                      </details>
                    {/if}
                  </li>
                {/each}
              </ul>
            {/if}
          </details>
        {/if}
      </section>
    {:else if !error}
      <div class="card" aria-hidden="true">
        <div class="skeleton sk-title"></div>
        <div class="skeleton" style="height: 52px; margin-top: 12px"></div>
        <div class="skeleton" style="height: 52px; margin-top: 10px"></div>
      </div>
    {/if}

    <!-- Nhận xét của Coach sau buổi trước: chỉ khi hôm nay chưa có lời AI mới. -->
    {#if prev}
      <section class="card prev" aria-labelledby="prev-h">
        <h2 id="prev-h">Nhận xét sau buổi {prev.when}</h2>
        <p>{prev.text}{#if prev.ai} <OriginBadge origin="ai" />{/if}</p>
      </section>
    {/if}

    <!-- Tiếp nối từ buổi trước: chỉ hiện khi buổi gần nhất có mục sai hoặc phải dùng gợi ý. -->
    {#if follow}
      <section class="card follow" aria-labelledby="follow-h">
        <h2 id="follow-h">Tiếp nối từ {follow.when}</h2>
        <ul class="list follow-list">
          {#each follow.items as w (w.item_id)}
            <li>
              <span class="ja f-text">{w.text}</span>
              {#if w.reading}<span class="ja muted small">{w.reading}</span>{/if}
              {#if w.meaning}<span class="small">{w.meaning}</span>{/if}
              <span class="f-note small" class:wrong={w.reason !== 'hinted'}>{w.note}</span>
              {#if w.cause}<span class="f-cause muted small">{w.cause}</span>{/if}
            </li>
          {/each}
        </ul>
        <p class="muted small">Các mục này sẽ quay lại sớm trong lượt ôn để kiểm tra sếp có tự nhớ được không.</p>
      </section>
    {/if}

    <!-- Knowledge Radar: Coach báo khi đủ căn cứ về tiến bộ ngoài lộ trình. -->
    <RadarNotice />

    <!-- Đề xuất đang chờ sếp duyệt: chỉ báo, duyệt ở màn Lingora Coach. -->
    {#if pendingProposal}
      <section class="card prop-card" class:reveal={cached.proposals === null} style="--i: 3" aria-labelledby="prop-h">
        <CoachOrb state="new" size={40} />
        <div class="prop-text">
          <h2 id="prop-h">Coach có một đề xuất mới</h2>
          <p class="prop-title">{pendingProposal.title}</p>
          {#if (proposals?.pending?.length ?? 0) > 1}<p class="muted small">Và {proposals.pending.length - 1} đề xuất khác đang chờ.</p>{/if}
        </div>
        <a class="btn soft sm" href="#/coach">Xem đề xuất</a>
      </section>
    {/if}
  </div>

  <!-- Cột phụ (laptop): mục tiêu và lý do chọn bài. Điện thoại: xếp sau kế hoạch. -->
  <aside class="stack-lg side" aria-label="Mục tiêu">
    {#if today}
      <section class="card goal-card" class:reveal={!cachedToday} style="--i: 3">
        <p class="eyebrow">Mục tiêu</p>
        {#if line}
          <div class="goal-line">
            <strong class="goal-name">{line.name}</strong>
            <span class="muted">
              {#if line.countdown}{line.countdown}{#if line.examDate}&nbsp;({line.examDate}){/if}{:else}Chưa đặt ngày thi{/if}
            </span>
            {#if goal?.minutes_per_day}<span class="muted small">{goal.minutes_per_day} phút mỗi ngày</span>{/if}
          </div>
          {#if !surveyOpen}
            <a class="goal-link" href="#/roadmap">Xem lộ trình <span aria-hidden="true">›</span></a>
          {/if}
        {:else}
          <p class="goal-name">Chưa đặt mục tiêu</p>
        {/if}

        {#if surveyOpen}
          <div class="callout" role="note">
            <p class="callout-title">{today.has_goal ? 'Lộ trình chưa sẵn sàng' : 'Chưa có lộ trình'}</p>
            <p class="muted small">
              {#if today.has_goal}
                Làm tiếp bài dò (~20 câu) để {brand.features.path} xếp lộ trình cho sếp. Trong lúc đó sếp vẫn học bình thường.
              {:else}
                Đặt mục tiêu và làm bài dò ngắn để {brand.features.path} xếp lộ trình. Trong lúc đó sếp vẫn học bình thường.
              {/if}
            </p>
            <a class="btn block" href="#/onboarding">{today.has_goal ? 'Làm tiếp bài dò' : 'Đặt mục tiêu'}</a>
          </div>
        {/if}
      </section>
    {:else if !error}
      <div class="card" aria-hidden="true">
        <div class="skeleton sk-title" style="width: 30%"></div>
        <div class="skeleton sk-line" style="width: 60%"></div>
        <div class="skeleton sk-line" style="width: 40%"></div>
      </div>
    {/if}
  </aside>
</div>

<style>
  /* ---- Hero: ngôn ngữ xanh của logo ---- */
  .hero {
    margin-bottom: 20px;
    position: relative;
    overflow: hidden;
    isolation: isolate;
    display: grid;
    gap: 10px;
    padding: 22px 20px 22px;
    border-radius: var(--radius-lg);
    color: #fff;
    background:
      radial-gradient(90% 120% at 100% 0%, rgba(31, 223, 150, 0.5), transparent 58%),
      linear-gradient(155deg, #068565 0%, #04664d 75%);
    box-shadow:
      0 2px 4px rgba(5, 70, 52, 0.12),
      0 18px 36px -14px rgba(5, 90, 66, 0.55);
  }
  /* Hai vòng mờ ở góc: gợi hình tròn của logo, không chiếm chỗ của chữ. */
  .hero::before,
  .hero::after {
    content: '';
    position: absolute;
    z-index: -1;
    border-radius: 50%;
    border: 1.5px solid rgba(255, 255, 255, 0.14);
    pointer-events: none;
  }
  .hero::before {
    width: 240px;
    height: 240px;
    right: -70px;
    bottom: -110px;
  }
  .hero::after {
    width: 400px;
    height: 400px;
    right: -150px;
    bottom: -190px;
    border-color: rgba(255, 255, 255, 0.08);
  }
  .hero-sk {
    background: linear-gradient(155deg, #068565, #04664d);
    min-height: 240px;
  }
  .hero-top {
    display: flex;
    align-items: baseline;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }
  .hero-brand {
    font-size: var(--fs-xs);
    font-weight: 700;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: #b9f5de;
  }
  .hero-date {
    font-size: var(--fs-sm);
    color: rgba(255, 255, 255, 0.82);
  }
  .hero h1 {
    margin: 6px 0 0;
    font-size: clamp(2rem, 7.5vw, 2.75rem);
    line-height: 1.08;
    letter-spacing: -0.03em;
    text-wrap: balance;
  }
  .hero-sub {
    margin: 0;
    max-width: 44ch;
    font-size: var(--fs-lg);
    line-height: 1.45;
    color: rgba(255, 255, 255, 0.92);
  }
  .hero-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 18px;
    margin-top: 14px;
  }
  /* Nút «Bắt đầu»: trắng trên nền xanh, to và là thứ nổi nhất trên màn. */
  .start {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 10px;
    min-height: 60px;
    padding: 0 30px;
    border-radius: 18px;
    background: #fff;
    color: var(--theme-ink);
    font-size: 1.25rem;
    font-weight: 750;
    letter-spacing: -0.01em;
    text-decoration: none;
    box-shadow:
      0 1px 2px rgba(0, 0, 0, 0.12),
      0 10px 22px -8px rgba(0, 40, 28, 0.5);
    touch-action: manipulation;
    transition:
      transform var(--dur-fast) var(--ease),
      box-shadow var(--dur) var(--ease);
  }
  .start:active {
    transform: scale(0.97);
  }
  .start:focus-visible,
  .hero-link:focus-visible {
    outline: 3px solid #fff;
    outline-offset: 3px;
  }
  @media (hover: hover) {
    .start:hover {
      transform: translateY(-1px);
      box-shadow:
        0 1px 2px rgba(0, 0, 0, 0.12),
        0 14px 26px -8px rgba(0, 40, 28, 0.6);
    }
  }
  .hero-link {
    display: inline-flex;
    align-items: center;
    min-height: 44px;
    color: #fff;
    font-weight: 650;
  }
  /* Không gạch chân: mũi tên cho biết đây là liên kết. */
  .hero-link::after {
    content: '›';
    margin-left: 6px;
    font-size: 1.2em;
    line-height: 1;
  }
  .hero-method {
    justify-self: start;
    max-width: 100%;
  }
  .hero-meta {
    margin: 0;
    font-size: var(--fs-sm);
    color: rgba(255, 255, 255, 0.8);
  }
  @media (max-width: 479.98px) {
    .hero-actions .start {
      flex: 1 1 100%;
    }
  }


  /* ---- Hero Lingora Coach: thẻ sáng, quả cầu xanh là điểm nhấn; nút chính vẫn chỉ một ---- */
  .coach-hero {
    margin-bottom: 20px;
    position: relative;
    overflow: hidden;
    isolation: isolate;
    display: grid;
    gap: 8px;
    justify-items: start;
    padding: 16px 18px 18px;
    border-radius: var(--radius-lg);
    background:
      radial-gradient(70% 90% at 0% 0%, color-mix(in srgb, var(--accent) 20%, transparent), transparent 62%),
      linear-gradient(180deg, #fff, var(--surface-2));
    border: 1px solid color-mix(in srgb, var(--theme) 18%, var(--line));
    box-shadow: var(--shadow);
  }
  .ch-top {
    display: flex;
    align-items: center;
    gap: 14px;
    width: 100%;
  }
  .ch-id {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: space-between;
    gap: 2px 12px;
  }
  .ch-brand {
    font-size: var(--fs-sm);
    font-weight: 750;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--theme-ink);
  }
  .ch-date {
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .ch-orb {
    display: inline-flex;
    border-radius: 50%;
  }
  .coach-hero h1 {
    margin: 2px 0 0;
    font-size: clamp(1.3rem, 5vw, 1.75rem);
    line-height: 1.12;
    letter-spacing: -0.025em;
    text-wrap: balance;
  }
  .ch-msg {
    margin: 0;
    max-width: 62ch;
    font-size: var(--fs-md);
    line-height: 1.5;
    color: var(--text);
  }
  /* Lớp số liệu: con số app tính lúc đọc, nhỏ hơn lời của Coach. */
  .ch-msg.ch-live {
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .ch-ev {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 2px 0 0;
    padding: 0;
    list-style: none;
  }
  .ch-ev li {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 4px 6px;
    align-items: baseline;
    padding: 4px 10px;
    border-radius: 999px;
    background: var(--theme-soft);
    font-size: var(--fs-sm);
  }
  .ch-ev strong {
    color: var(--theme-ink);
  }
  .ch-go {
    margin-top: 6px;
    min-height: 52px;
    padding: 0 22px;
    font-size: 1.05rem;
    border-radius: 16px;
    white-space: nowrap;
  }
  /* Lối phụ (ôn nhanh 5 phút) dưới nút chính: chữ liên kết, vùng chạm đủ 44px. */
  .ch-alt {
    display: inline-flex;
    align-items: center;
    min-height: 44px;
    margin-left: 14px;
    font-weight: 600;
  }
  @media (max-width: 479.98px) {
    .ch-go {
      width: 100%;
      justify-content: center;
      /* Nhãn dài («Bắt đầu bài học hôm nay · khoảng 12 phút») được xuống dòng thay vì tràn khung. */
      white-space: normal;
      text-align: center;
      padding: 10px 18px;
    }
    .ch-alt {
      display: flex;
      justify-content: center;
      margin: 2px 0 -6px;
    }
  }

  /* ---- Thời gian đã học và «Tiếp nối từ buổi trước» ---- */
  .study {
    display: grid;
    gap: 6px;
    margin: -4px 0 10px;
  }
  .follow h2,
  .prev h2 {
    margin: 0 0 6px;
    font-size: var(--fs-md);
  }
  .prev p {
    margin: 0;
    line-height: 1.5;
  }
  .follow-list > li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 10px;
    padding: 8px 0;
  }
  .f-text {
    font-size: var(--fs-lg);
    font-weight: 600;
  }
  .f-note {
    flex: 1 1 100%;
    color: var(--theme-ink);
  }
  .f-cause {
    flex: 1 1 100%;
    line-height: 1.45;
  }
  .f-note.wrong {
    color: var(--danger, #b42318);
  }
  @media (min-width: 1024px) {
    .coach-hero {
      padding: 28px 32px;
    }
  }

  /* ---- Thẻ «Coach có một đề xuất mới» ---- */
  .prop-card {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 12px 14px;
    border-color: color-mix(in srgb, var(--theme) 22%, var(--line));
  }
  .prop-text {
    flex: 1 1 200px;
    min-width: 0;
  }
  .prop-text h2 {
    margin: 0;
    font-size: var(--fs-md);
  }
  .prop-text p {
    margin: 2px 0 0;
  }
  .prop-title {
    font-weight: 600;
  }

  /* ---- Kế hoạch hôm nay ---- */
  .section-head.first {
    margin-top: 0;
  }
  .blocks {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
  }
  .blocks > li + li {
    border-top: 1px solid var(--line);
  }
  a.row-link {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 60px;
    padding: 8px 4px;
    margin: 0 -4px;
    color: inherit;
    text-decoration: none;
    border-radius: 10px;
    transition: background-color var(--dur-fast);
  }
  a.row-link:active {
    background: var(--surface-2);
  }
  .tick {
    flex: none;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    border: 2px solid var(--line-strong);
    color: #fff;
    font-size: var(--fs-sm);
    font-weight: 700;
  }
  .row-link.done .tick {
    background: var(--theme);
    border-color: var(--theme);
  }
  .row-link.done .title {
    color: var(--muted);
  }
  .block-text {
    flex: 1;
    min-width: 0;
    display: grid;
  }
  .title {
    font-weight: 650;
  }
  .chev {
    flex: none;
    color: var(--faint);
    font-size: 1.5rem;
    line-height: 1;
    transition:
      transform var(--dur-fast) var(--ease),
      color var(--dur-fast);
  }
  @media (hover: hover) {
    a.row-link:hover {
      background: var(--surface-2);
    }
    a.row-link:hover .chev {
      transform: translateX(3px);
      color: var(--theme);
    }
  }
  .plan-foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 12px;
    margin-top: 12px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }
  .note {
    margin: 8px 0 0;
  }

  /* ---- Mục tiêu và lời nhắc làm bài dò ---- */
  .goal-line {
    display: grid;
    gap: 2px;
  }
  .goal-name {
    margin: 0;
    font-size: var(--fs-xl);
    font-weight: 750;
    letter-spacing: -0.02em;
  }
  a.goal-link {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 44px;
    font-weight: 600;
    text-decoration: none;
  }
  .callout {
    display: grid;
    gap: 8px;
    margin-top: 14px;
    padding: 14px;
    border-radius: var(--radius-sm);
    background: var(--theme-soft);
    border-left: 4px solid var(--theme);
  }
  .callout p {
    margin: 0;
  }
  .callout-title {
    font-weight: 700;
    color: var(--theme-ink);
  }

  /* «Vì sao»: gập lại, mở ra mới thấy lý do và các mục được chọn. */
  .why {
    margin-top: 12px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }
  .why summary {
    cursor: pointer;
    font-weight: 600;
    color: var(--muted);
    min-height: 28px;
  }
  .why[open] summary {
    margin-bottom: 8px;
  }
  .reasons {
    margin: 0 0 8px;
    padding-left: 18px;
  }
  .reasons:empty {
    display: none;
  }
  .why-sum {
    margin: 10px 0 0;
  }
  .why-sum + .why {
    margin-top: 8px;
  }
  /* Tầng thứ ba: chi tiết điểm của một bài, gập trong dòng của bài đó. */
  .score {
    grid-column: 1 / -1;
  }
  .score summary {
    cursor: pointer;
    color: var(--muted);
    min-height: 24px;
  }
  .score-parts {
    margin: 4px 0 0;
    padding: 0;
    list-style: none;
    max-width: 22rem;
  }
  .score-parts > li {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    padding: 2px 0;
  }
  .score-total {
    border-top: 1px solid var(--line);
    font-weight: 600;
  }
  .cur-group {
    display: grid;
    gap: 10px;
    margin-top: 18px;
  }
  .focus {
    display: grid;
    gap: 4px;
    margin: 0 0 12px;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--theme-soft);
  }
  .focus .eyebrow,
  .focus-unit,
  .focus-line {
    margin: 0;
  }
  .focus-line {
    line-height: 1.5;
  }
  .cur-head {
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    font-size: var(--fs-md);
    font-weight: 650;
  }
  .cur-icon {
    flex: none;
    color: var(--theme);
  }
  .cur-grammar,
  .cur-tiles,
  .cur-words {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  /* Trong thẻ này liên kết là cả khối chạm được: không gạch chân, giữ màu chữ. */
  .curriculum a:not(.btn) {
    color: inherit;
    text-decoration: none;
  }
  .cur-grammar {
    display: grid;
    gap: 10px;
  }
  .cur-grammar a {
    display: grid;
    gap: 4px;
    padding: 4px 2px;
  }
  .cur-pattern {
    font-size: var(--fs-xl);
    font-weight: 650;
  }
  .cur-tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(96px, 1fr));
    gap: 10px;
  }
  .cur-tile {
    display: grid;
    justify-items: center;
    gap: 2px;
    padding: 14px 8px;
    text-align: center;
    border: 1px solid var(--line);
    border-radius: var(--radius);
    background: var(--surface-2);
    transition: border-color var(--dur-fast) var(--ease);
  }
  .cur-tile:hover {
    border-color: var(--line-strong);
  }
  .cur-glyph {
    font-size: var(--fs-3xl);
    line-height: 1.2;
    color: var(--theme);
    font-weight: 600;
  }
  .cur-hv {
    font-size: var(--fs-sm);
    color: var(--muted);
    text-transform: uppercase;
    letter-spacing: 0.04em;
  }
  .cur-words li {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 6px 16px;
    padding: 12px 0;
    border-bottom: 1px solid var(--line);
  }
  .cur-words li:first-child {
    padding-top: 4px;
  }
  .cur-word {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 8px;
    min-width: 0;
  }
  .cur-written {
    font-size: var(--fs-lg);
    font-weight: 650;
  }
  .cur-words .cur-gloss {
    text-align: right;
    max-width: 55%;
  }
  .cur-foot {
    margin: 12px 0 0;
  }
  .curriculum .btn {
    margin-top: 12px;
  }
  .picks {
    margin-top: 8px;
    max-height: 300px;
    overflow-y: auto;
  }
  /* Một cột: tên mục, rồi lý do bên dưới (tên mẫu ngữ pháp dài đẩy lý do thành cột chữ hẹp). */
  .picks > li {
    display: grid;
    gap: 4px;
    padding: 10px 0;
  }
  .picks > li > .muted {
    line-height: 1.5;
  }
  .pick-text {
    font-size: var(--fs-lg);
    font-weight: 600;
  }

  @media (min-width: 1024px) {
    .hero {
      padding: 30px 32px 30px;
    }
    .hero-sub {
      font-size: var(--fs-xl);
      max-width: 36ch;
    }
    .side {
      position: sticky;
      top: calc(var(--topbar-h) + 24px);
    }
  }
  .pick-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
  }
  .pick-note {
    color: var(--theme-ink);
    font-size: var(--fs-sm);
    font-weight: 600;
  }
  .pick-reading {
    color: var(--muted);
    font-size: var(--fs-sm);
  }
  .pick-meaning {
    font-size: var(--fs-sm);
  }
  .optional-head {
    margin: 12px 0 4px;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    font-size: var(--fs-xs, 0.75rem);
  }
</style>

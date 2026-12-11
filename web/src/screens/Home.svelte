<script>
  /**
   * Màn Hôm nay: trả lời «giờ mình nên làm gì?» trong một cái nhìn.
   * Hero = thẻ Lingora Coach khi brief đã sẵn sàng và có lời (AI hoặc luật; chỉ lời AI mới có nhãn «Lingora Coach soạn»);
   * không có brief, brief chưa có lời, thiếu dữ liệu hoặc ngoại tuyến thì giữ hero Lingora Quick
   * (một nút «Bắt đầu»; xong buổi 5 phút thì nút chuyển sang việc kế tiếp). Coach chỉ đọc kết quả đã lưu, không gọi AI ở đây.
   * Dưới hero: kế hoạch hôm nay (danh sách việc, số thẻ thật), mục tiêu + lời nhắc làm bài dò nếu
   * lộ trình chưa chốt (việc phụ, không chặn học), rồi chữ Hán gợi ý ở hàng riêng, nhẹ hơn.
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import { href } from '../router.js';
  import OriginBadge from '../components/OriginBadge.svelte';
  import CoachOrb from '../components/CoachOrb.svelte';
  import MethodChip from '../components/MethodChip.svelte';
  import { actionLabel, briefHero, orbState } from '../coach-state.js';
  import { localToday, surveyUnfinished } from '../onboarding.js';
  import { goalLine, heroOf, planHint, planRows } from '../home-view.js';

  // Số liệu lần trước (nếu có) hiện ngay, rồi vẫn tải bản mới; chưa có gì thì hiện khung chờ.
  const cached = {
    summary: peek('/summary') ?? null,
    today: peek('/today') ?? null,
    goal: peek('/goal') ?? null,
    suggestions: peek('/kanji/suggestions')?.suggestions ?? null,
    brief: peek('/coach/brief') ?? null,
    proposals: peek('/coach/proposals') ?? null,
  };
  let summary = $state(cached.summary);
  let today = $state(cached.today);
  let goalMeta = $state(cached.goal);
  let suggestions = $state(cached.suggestions);
  // Coach: mọi lệnh chỉ đọc kết quả đã lưu. Máy chủ chưa có (404) hay lỗi thì coi như chưa có Coach.
  let brief = $state(cached.brief);
  let proposals = $state(cached.proposals);
  let coachInsights = $state(peek('/coach/insights?limit=20') ?? null);
  let coachJobs = $state(peek('/ai/jobs') ?? null);
  let briefSettled = $state(cached.brief !== null);
  let error = $state('');
  let lookup = $state('');
  let extraBusy = $state(false);
  let extraNote = $state('');

  // Có số cũ thì không chạy lại hiệu ứng hiện ra khi số mới về.
  const cachedToday = cached.today !== null;
  const cachedSugg = cached.suggestions !== null;

  onMount(async () => {
    // Các lệnh tải song song; mục tiêu, tổng quan kho và gợi ý kanji không bắt buộc nên lỗi bị bỏ qua.
    const [t, s, g, k] = await Promise.allSettled([api.today(), api.summary(), api.goal(), api.kanjiSuggestions()]);
    if (t.status === 'fulfilled') today = t.value;
    else error = t.reason.message;
    if (s.status === 'fulfilled') summary = s.value;
    if (g.status === 'fulfilled') goalMeta = g.value;
    suggestions = k.status === 'fulfilled' ? k.value.suggestions : (suggestions ?? []);
  });

  onMount(async () => {
    const [b, p, i, j] = await Promise.allSettled([api.coachBrief(), api.coachProposals(), api.coachInsights(5), api.aiJobs('')]);
    brief = b.status === 'fulfilled' ? b.value : null;
    proposals = p.status === 'fulfilled' ? p.value : null;
    if (i.status === 'fulfilled') coachInsights = i.value;
    if (j.status === 'fulfilled') coachJobs = j.value;
    briefSettled = true;
  });

  // «Học thêm»: thêm một lô thẻ mới cho hôm nay; ngày dự kiến đạt mục tiêu tính lại ở màn lộ trình.
  async function learnMore() {
    extraBusy = true;
    extraNote = '';
    try {
      const r = await api.planExtra();
      extraNote = r.message || (r.added > 0 ? `Đã thêm ${r.added} mục mới cho hôm nay.` : 'Hiện chưa có thêm mục mới phù hợp.');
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
  const orb = $derived(orbState(brief, coachJobs, coachInsights, proposals));
  const pendingProposal = $derived((proposals?.pending ?? [])[0] ?? null);
  const goal = $derived(goalMeta?.goal ?? null);
  const surveyOpen = $derived(surveyUnfinished(today));
  const hero = $derived(today ? heroOf(today, goal) : null);
  const rows = $derived(planRows(today));
  const doneCount = $derived(rows.filter((r) => r.done).length);
  const hint = $derived(planHint(today));
  const line = $derived(goalLine(goal, localToday()));
  // Chỉ mời «Học thêm» khi đã có lộ trình và đã đạt mục tiêu: lúc đó mới là việc ngoài kế hoạch.
  const canExtra = $derived(Boolean(today?.has_goal && !today?.survey_pending && today?.levels?.goal));

  const dateLabel = (() => {
    const s = new Intl.DateTimeFormat('vi-VN', { weekday: 'long', day: 'numeric', month: 'numeric' }).format(new Date());
    return s.charAt(0).toUpperCase() + s.slice(1);
  })();

  function openKanji(event) {
    event.preventDefault();
    const ch = [...lookup.trim()][0];
    if (ch) location.hash = href('kanji', ch);
  }
</script>

{#if error}
  <p class="error">{error}</p>
{/if}

<!-- Hero: thẻ Lingora Coach khi brief sẵn sàng có lời; còn lại Lingora Quick. Đúng một nút chính. -->
{#if coachHero}
  <section class="coach-hero card" class:reveal={cached.brief === null} aria-labelledby="coach-title">
    <div class="ch-top">
      <CoachOrb state={orb} size={56} />
      <div class="ch-id">
        <span class="ch-brand">{brand.features.coach}</span>
        <span class="ch-date">{dateLabel}</span>
      </div>
    </div>
    <h1 id="coach-title">{coachHero.title}</h1>
    <p class="ch-msg">{coachHero.message}</p>
    {#if coachHero.source === 'ai'}
      <p class="ch-mark"><OriginBadge origin="ai" /></p>
    {/if}
    {#if coachHero.evidence?.length}
      <ul class="ch-ev" aria-label="Căn cứ">
        {#each coachHero.evidence as e (e.label + e.value)}
          <li><span class="muted">{e.label}</span> <strong>{e.value}</strong></li>
        {/each}
      </ul>
    {/if}
    {#if coachHero.action?.href}
      <div class="ch-actions">
        <a class="btn primary lg ch-go" href={coachHero.action.href}>
          <svg viewBox="0 0 24 24" width="18" height="18" aria-hidden="true">
            <path d="M8 5.5v13l11-6.5z" fill="currentColor" stroke="currentColor" stroke-width="2" stroke-linejoin="round" />
          </svg>
          <span>{actionLabel(coachHero.action)}</span>
        </a>
        <a class="ch-link" href="#/coach">Lingora Coach nhớ gì về sếp <span aria-hidden="true">›</span></a>
      </div>
    {/if}
  </section>
{:else if hero && briefSettled}
  <section class="hero" class:reveal={!cachedToday} aria-labelledby="hero-title">
    <div class="hero-top">
      <span class="hero-brand">{brand.features.quick}</span>
      <span class="hero-date">{dateLabel}</span>
    </div>
    <h1 id="hero-title">{hero.title}</h1>
    <p class="hero-sub">{hero.sub}</p>
    <div class="hero-actions">
      <a class="start" href={hero.primary.href} title={brand.features.quick}>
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
    <div class="hero-method"><MethodChip id="five-minute-rule" tone="dark" /></div>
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
    {/if}

    {#if summary && summary.n5_common_total === 0}
      <p class="notice small">Kho chưa có từ N5. Xem trang <a href="#/sources">Nguồn dữ liệu</a> để biết dữ liệu gốc đã nạp chưa.</p>
    {/if}

    <!-- Kế hoạch hôm nay: danh sách việc ngắn, số thẻ thật từ máy chủ. -->
    {#if today}
      <section class="card plan" class:reveal={!cachedToday} style="--i: 2" aria-label="Kế hoạch hôm nay">
        <div class="section-head first">
          <h2>Kế hoạch hôm nay</h2>
          <span class="muted small">{doneCount}/{rows.length} việc xong</span>
        </div>
        <ul class="blocks">
          {#each rows as r (r.key)}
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
        {#if hint || canExtra}
          <div class="plan-foot">
            {#if hint}<span class="muted small">{hint}</span>{/if}
            {#if canExtra}
              <button class="btn sm soft" type="button" disabled={extraBusy} onclick={learnMore}>Thêm bài mới cho hôm nay</button>
            {/if}
          </div>
        {/if}
        {#if extraNote}<p class="muted small note" role="status">{extraNote}</p>{/if}
        {#if today.why.length || today.picks.length}
          <details class="why">
            <summary>Vì sao hôm nay học những bài này</summary>
            <ul class="reasons">
              {#each today.why as w (w)}<li>{w}</li>{/each}
            </ul>
            {#if today.picks.length}
              <ul class="list picks">
                {#each today.picks as p (p.item_id)}
                  <li>
                    <span class="pick-head">
                      <span class="ja pick-text">{p.text}</span>
                      {#if p.reading}<span class="ja pick-reading">{p.reading}</span>{/if}
                      {#if p.meaning}<span class="pick-meaning">{p.meaning}</span>{/if}
                    </span>
                    <span class="muted small">{p.reason}</span>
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

<!-- Hàng phụ: chữ Hán gợi ý và tra chữ, nhẹ hơn kế hoạch. -->
<section class="kanji-zone" aria-label="Chữ Hán">
  <div class="kz-head">
    <div>
      <h2>Chữ Hán gợi ý</h2>
      <p class="muted small">Cùng thành phần với chữ sếp đã học. Bấm vào chữ rồi chọn “Luyện tập chữ này”.</p>
    </div>
    <form class="lookup" onsubmit={openKanji}>
      <input
        class="input ja"
        bind:value={lookup}
        placeholder="Tra chữ, ví dụ 学"
        maxlength="4"
        autocomplete="off"
        aria-label="Chữ Hán cần tra"
      />
      <button class="btn" type="submit">Mở</button>
    </form>
  </div>

  {#if suggestions === null}
    <ul class="tiles" aria-hidden="true">
      {#each [0, 1, 2, 3, 4] as n (n)}<li class="skeleton tile-sk"></li>{/each}
    </ul>
  {:else if suggestions.length}
    <ul class="tiles">
      {#each suggestions.slice(0, 5) as g, i (g.ch)}
        <li class:reveal={!cachedSugg} style="--i: {i + 1}">
          <a class="tile" href={href('kanji', g.ch)} title={g.reason}>
            <span class="ja kanji">{g.ch}</span>
            <span class="tile-text">
              {#if g.han_viet.length}
                <strong class="hv">{g.han_viet.join(', ')}</strong>
              {/if}
              {#if g.meaning}<span class="mean">{g.meaning}</span>{/if}
              {#if g.han_viet.length && g.han_viet_origin}<OriginBadge origin={g.han_viet_origin} aiLabel="Lingora Coach soạn" />{/if}
            </span>
          </a>
        </li>
      {/each}
    </ul>
  {/if}

  <div class="parts">
    <span class="muted small">Bản đồ thành phần</span>
    <span class="chips">
      {#each ['木', '亻', '口', '氵'] as part (part)}
        <a class="chip ja" href={href('component', part)}>{part}</a>
      {/each}
    </span>
  </div>
</section>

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
    text-decoration: underline;
    text-decoration-color: rgba(255, 255, 255, 0.5);
    text-underline-offset: 4px;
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
    gap: 10px;
    justify-items: start;
    padding: 22px 20px;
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
  .coach-hero h1 {
    margin: 6px 0 0;
    font-size: clamp(1.6rem, 6vw, 2.25rem);
    line-height: 1.12;
    letter-spacing: -0.025em;
    text-wrap: balance;
  }
  .ch-msg {
    margin: 0;
    max-width: 62ch;
    font-size: var(--fs-lg);
    line-height: 1.5;
    color: var(--text);
  }
  .ch-mark {
    margin: -2px 0 0;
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
    padding: 6px 12px;
    border-radius: 999px;
    background: var(--theme-soft);
    font-size: var(--fs-sm);
  }
  .ch-ev strong {
    color: var(--theme-ink);
  }
  .ch-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 18px;
    margin-top: 10px;
    width: 100%;
  }
  .ch-go {
    min-height: 60px;
    padding: 0 22px;
    font-size: 1.1rem;
    border-radius: 18px;
    text-align: center;
  }
  .ch-link {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    min-height: 44px;
    font-weight: 600;
    text-decoration: none;
  }
  @media (max-width: 479.98px) {
    .ch-go {
      flex: 1 1 100%;
      padding: 0 14px;
      font-size: 1.02rem;
    }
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
  .picks {
    margin-top: 8px;
    max-height: 300px;
    overflow-y: auto;
  }
  .picks > li {
    display: grid;
    grid-template-columns: minmax(3.5em, auto) 1fr;
    gap: 4px 12px;
    align-items: baseline;
    padding: 10px 0;
  }
  .pick-text {
    font-size: var(--fs-lg);
    font-weight: 600;
  }

  /* ---- Hàng chữ Hán: nhẹ, không cạnh tranh với kế hoạch ---- */
  .kanji-zone {
    margin-top: 32px;
    padding-top: 20px;
    border-top: 1px solid var(--line);
  }
  .kz-head {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    justify-content: space-between;
    gap: 12px 24px;
    margin-bottom: 12px;
  }
  .kz-head h2 {
    margin: 0;
    font-size: var(--fs-md);
    color: var(--muted);
  }
  .kz-head p {
    margin: 2px 0 0;
  }
  .lookup {
    display: flex;
    gap: 8px;
    width: 100%;
    max-width: 340px;
  }
  .lookup input {
    flex: 1;
    min-width: 0;
    font-size: 1.1rem;
  }
  .tiles {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
  /* Dưới 1024px chỉ hiện 4 ô để lưới đều hàng. */
  .tiles > li:nth-child(5) {
    display: none;
  }
  .tile-sk {
    height: 64px;
    border-radius: var(--radius-sm);
  }
  a.tile {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 64px;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: transparent;
    color: inherit;
    text-decoration: none;
    transition:
      background-color var(--dur-fast),
      border-color var(--dur-fast);
  }
  a.tile:active {
    background: var(--card);
  }
  @media (hover: hover) {
    a.tile:hover {
      background: var(--card);
      border-color: var(--line-strong);
    }
  }
  .kanji {
    flex: none;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 12px;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-size: 1.6rem;
  }
  .tile-text {
    min-width: 0;
    display: grid;
    line-height: 1.3;
  }
  .mean {
    font-weight: 600;
    overflow-wrap: break-word;
  }
  .hv {
    color: var(--theme);
    text-transform: uppercase;
    font-size: var(--fs-sm);
  }
  .parts {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
    margin-top: 14px;
  }
  .parts .chip {
    min-width: 40px;
    min-height: 40px;
    font-size: 1.15rem;
    background: transparent;
  }

  @media (min-width: 1024px) {
    .hero {
      padding: 30px 32px 30px;
    }
    .hero-sub {
      font-size: var(--fs-xl);
      max-width: 36ch;
    }
    .tiles {
      grid-template-columns: repeat(5, minmax(0, 1fr));
    }
    .tiles > li:nth-child(5) {
      display: block;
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
  .pick-reading {
    color: var(--muted);
    font-size: var(--fs-sm);
  }
  .pick-meaning {
    font-size: var(--fs-sm);
  }
</style>

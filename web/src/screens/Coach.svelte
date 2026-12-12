<script>
  /**
   * Lingora Coach (#/coach, #/ai). Người đồng hành của sếp:
   *   1. Đầu trang: quả cầu, lời của Coach hôm nay, ba chỉ số thật.
   *   2. Đề xuất chờ duyệt (áp dụng hoặc giữ nguyên), lịch sử thu gọn kèm đánh giá.
   *   3. Tổng kết tuần.  4. Em đã nhận thấy (nhận định kèm căn cứ).  5. Em nhớ gì về sếp.
   *   6. Thẻ dẫn sang “Quản trị AI” (#/ai-admin): kết nối, hàng đợi, mô hình AI (Coach đợt 6 tách ra).
   * Mọi lệnh GET của Coach chỉ đọc kết quả đã lưu; server chưa có (404) thì mục đó hiện lời giải thích, không vỡ trang.
   */
  import { onMount, tick } from 'svelte';
  import { flashFresh, onAiDone } from '../ai-watch.js';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import OriginBadge from '../components/OriginBadge.svelte';
  import CoachOrb from '../components/CoachOrb.svelte';
  import MixBars from '../components/MixBars.svelte';
  import { preparingSummary } from '../coach.js';
  import {
    actionLabel,
    changeSummary,
    coachStats,
    formatMetric,
    hasUnseen,
    insightEvent,
    insightKind,
    memorySections,
    metricChange,
    orbState,
    proposalStatusLabel,
    runningCoachJobs,
    splitProposals,
    verdictLine,
    weekLabel,
  } from '../coach-state.js';

  /** Tự làm mới kết nối và việc nền khi đang mở màn (để quả cầu và thẻ Quản trị AI đúng trạng thái). */
  const REFRESH_MS = 10_000;

  let health = $state(peek('/ai/health') ?? null);
  let jobs = $state(peek('/ai/jobs') ?? null);
  let queueError = $state('');

  // ---- Người đồng hành. undefined = đang tải; null = máy chủ chưa có hoặc lỗi ----
  let brief = $state(peek('/coach/brief'));
  let proposals = $state(peek('/coach/proposals'));
  let weekly = $state(peek('/coach/weekly'));
  let insights = $state(peek('/coach/insights?limit=20'));
  let memory = $state(peek('/coach/memory'));
  let roadmap = $state(peek('/roadmap'));
  // Quyết định của sếp trong lúc đang mở màn: id đề xuất → bản máy chủ trả về.
  let decided = $state({});
  let deciding = $state(0);
  let decideError = $state('');
  // Nhận định chưa xem lúc mở màn: giữ nhãn «Mới» trong lần xem này dù đã báo «đã xem».
  let freshIds = $state([]);
  let proposalsOpen = $state(false);

  const val = (r) => (r.status === 'fulfilled' ? r.value : null);

  async function loadCoach() {
    const [b, p, w, i, m, r] = await Promise.allSettled([
      api.coachBrief(),
      api.coachProposals(),
      api.coachWeekly(),
      api.coachInsights(20),
      api.coachMemory(),
      api.roadmap(),
    ]);
    brief = val(b);
    proposals = val(p);
    weekly = val(w);
    insights = val(i);
    memory = val(m);
    roadmap = val(r);
    markSeen();
  }

  // Danh sách nhận định đã hiện thì báo «đã xem» một lần (lệnh này không gọi AI). Lỗi thì bỏ qua.
  async function markSeen() {
    if (!hasUnseen(insights)) return;
    const ids = insights.items.filter((x) => x.unseen).map((x) => x.id);
    freshIds = [...new Set([...freshIds, ...ids])];
    await tick();
    try {
      await api.coachInsightsSeen();
    } catch {
      // Không báo được thì lần mở sau còn «Mới»; không ảnh hưởng gì khác.
    }
  }

  async function decide(p, accept) {
    deciding = p.id;
    decideError = '';
    try {
      const r = accept ? await api.coachAccept(p.id) : await api.coachReject(p.id);
      decided = { ...decided, [p.id]: r };
    } catch (e) {
      decideError = e.message;
    } finally {
      deciding = 0;
    }
  }

  let wasRunning = false;

  async function loadQueue() {
    try {
      const [h, all] = await Promise.all([api.aiHealth(), api.aiJobs('')]);
      health = h;
      jobs = all;
      queueError = '';
      // Việc Coach vừa chạy xong thì tải lại phần người đồng hành để thấy kết quả mới.
      const running = runningCoachJobs(all).length > 0;
      if (wasRunning && !running) loadCoach();
      wasRunning = running;
    } catch (e) {
      queueError = e.message;
    }
  }

  // Việc AI xong (bất kỳ việc nào, kể cả việc xếp từ màn khác): tải lại phần người đồng hành, nháy phần đổi.
  onMount(() =>
    onAiDone(async () => {
      // Nội dung không đổi (việc nền chỉ soạn trước nghĩa, ví dụ) thì không nháy.
      const snap = () => JSON.stringify([brief?.layers, brief?.title, weekly, insights?.items?.map((x) => x.id), proposals]);
      const before = snap();
      await loadCoach();
      if (snap() !== before) flashFresh();
    }),
  );

  onMount(() => {
    loadCoach();
    loadQueue();
    const timer = setInterval(loadQueue, REFRESH_MS);
    return () => clearInterval(timer);
  });

  function when(ts) {
    return ts ? new Date(ts).toLocaleString('vi-VN', { dateStyle: 'short', timeStyle: 'short' }) : '';
  }
  function day(ts) {
    return ts ? new Date(ts).toLocaleDateString('vi-VN', { day: 'numeric', month: 'numeric' }) : '';
  }

  // ---- Suy ra cho người đồng hành ----
  const offline = $derived(brief?.state === 'offline' || (health !== null && (!health.configured || !health.ok)));
  const orb = $derived.by(() => {
    const st = orbState(brief ?? null, jobs, insights, proposals);
    // Máy chủ cũ chưa có brief: chưa nối AI thì quả cầu mất màu thay vì «idle».
    return st === 'idle' && health && !health.configured ? 'offline' : st;
  });
  const stats = $derived(coachStats(brief, memory, roadmap));
  const lists = $derived(splitProposals(proposals));
  const pendingList = $derived(lists.pending.map((p) => (decided[p.id] ? { ...p, ...decided[p.id] } : p)));
  const sections = $derived(memorySections(memory?.profile));
  const report = $derived(weekly?.report ?? null);
  const items = $derived(insights?.items ?? []);
  const loadingCoach = $derived(brief === undefined);

  const prep = $derived(preparingSummary(jobs));
</script>

{#if queueError}<p class="error">{queueError}</p>{/if}

<!-- 1. Đầu trang: quả cầu, lời của Coach hôm nay, ba chỉ số thật (chỉ số không có dữ liệu thì ẩn). -->
<header class="co-head card" class:reveal={brief === undefined} aria-labelledby="co-title">
  <div class="co-orb"><CoachOrb state={orb} size={80} /></div>
  <div class="co-body">
    <h1 id="co-title">{brand.features.coach}</h1>
    <p class="co-sub">Người đồng hành trên hành trình của sếp</p>

    {#if loadingCoach}
      <div class="co-sk" aria-busy="true" aria-label="Đang tải">
        <div class="skeleton" style="height: 18px; width: 85%"></div>
        <div class="skeleton" style="height: 18px; width: 60%"></div>
      </div>
    {:else if brief?.message}
      {#if brief.title}<p class="co-title">{brief.title}</p>{/if}
      <p class="co-text">{brief.message}</p>
      {#if brief.source === 'ai'}<p class="co-mark"><OriginBadge origin="ai" /></p>{/if}
      {#if brief.evidence?.length}
        <ul class="chips-ev" aria-label="Căn cứ">
          {#each brief.evidence as e (e.label + e.value)}
            <li><span class="muted">{e.label}</span> <strong>{e.value}</strong></li>
          {/each}
        </ul>
      {/if}
      {#if offline}
        <p class="calm small">Em đang ngoại tuyến nên chưa soạn được lời mới; đây là lời em đã lưu gần nhất.</p>
      {/if}
    {:else if brief?.state === 'needs_data'}
      <p class="co-text">Chào sếp, em là Lingora Coach. Em sẽ làm quen với cách học của sếp từng bước, rồi mới nhận định và đề xuất.</p>
      <p class="calm">{brief.needs ?? 'Sếp học thêm một vài buổi, em sẽ có đủ dữ liệu để nói điều có căn cứ.'}</p>
    {:else if offline}
      <p class="calm">
        {#if health && health.configured && !health.ok}
          Dịch vụ AI hiện không trả lời nên em tạm chưa soạn được nhận định mới. Em sẽ tự thử lại sau.
        {:else}
          Dịch vụ AI chưa được nối nên em chưa soạn được nhận định mới.
        {/if}
        Sếp vẫn ôn và học bình thường; những gì em đã lưu vẫn ở bên dưới.
      </p>
    {:else if orb === 'analyzing'}
      <p class="co-text">Em đang xem lại việc học gần đây của sếp. Có kết quả em sẽ báo ở đây.</p>
    {:else}
      <p class="co-text">Chào sếp. Hôm nay em chưa có gì mới để nói. Khi sếp học thêm, em sẽ nhận định và đề xuất ở đây.</p>
      {#if brief?.needs}<p class="calm">{brief.needs}</p>{/if}
    {/if}

    {#if stats.length}
      <dl class="co-stats" style="--n: {stats.length}">
        {#each stats as s (s.key)}
          <div class="co-stat">
            <dd class="num">{s.value}</dd>
            <dt>{s.label}</dt>
            {#if s.sub}<dd class="sub">{s.sub}</dd>{/if}
          </div>
        {/each}
      </dl>
    {/if}
    {#if brief?.action?.href}
      <a class="btn primary co-go" href={brief.action.href}>{actionLabel(brief.action)}</a>
    {/if}
  </div>
</header>

<div class="layout-main-side co-grid">
  <div class="stack-lg">
    <!-- 2. Đề xuất chờ duyệt. -->
    <section class="card" aria-labelledby="co-prop">
      <div class="row between head-row">
        <h2 id="co-prop">Đề xuất chờ duyệt</h2>
        {#if pendingList.length}<span class="badge warn">{pendingList.length} đề xuất</span>{/if}
      </div>
      {#if decideError}<p class="error small">{decideError}</p>{/if}
      {#if proposals === undefined}
        <div class="skeleton" style="height: 120px; border-radius: 12px" aria-busy="true" aria-label="Đang tải"></div>
      {:else if pendingList.length}
        <div class="stack">
          {#each pendingList as p (p.id)}
            <article class="prop" class:settled={p.status !== 'pending'} aria-labelledby="pp-{p.id}">
              <div class="prop-top">
                <span class="badge" class:ok={p.status === 'accepted'}>{proposalStatusLabel(p.status)}</span>
                <OriginBadge origin="ai" />
              </div>
              <h3 id="pp-{p.id}">{p.title}</h3>
              {#if p.rationale}<p class="rationale">{p.rationale}</p>{/if}
              {#if p.change?.type === 'mix'}
                <MixBars current={p.change.current} proposed={p.change.proposed} />
              {:else if p.change?.text}
                <p class="method"><span class="eyebrow">Cách học</span>{p.change.text}</p>
              {/if}
              {#if p.evidence?.length}
                <div class="evid">
                  <p class="eyebrow">Căn cứ đề xuất</p>
                  <ul>
                    {#each p.evidence as e (e.label + e.value)}
                      <li><span class="muted">{e.label}</span><strong>{e.value}</strong></li>
                    {/each}
                  </ul>
                </div>
              {/if}
              {#if p.status === 'pending'}
                <p class="muted small dur">Nếu sếp đồng ý, em áp dụng trong {p.duration_days} ngày rồi đánh giá lại.</p>
                <div class="actions">
                  <button class="btn primary" type="button" disabled={deciding === p.id} onclick={() => decide(p, true)}>
                    {deciding === p.id ? 'Đang lưu…' : `Áp dụng trong ${p.duration_days} ngày`}
                  </button>
                  <button class="btn" type="button" disabled={deciding === p.id} onclick={() => decide(p, false)}>Giữ nguyên</button>
                </div>
              {:else if p.status === 'accepted'}
                <p class="settled-note ok" role="status">
                  Em đã áp dụng. Trong {p.duration_days} ngày tới em xếp bài theo đề xuất này, rồi đánh giá xem có hiệu quả không.
                </p>
              {:else}
                <p class="settled-note" role="status">Em giữ nguyên kế hoạch hiện tại.</p>
              {/if}
            </article>
          {/each}
        </div>
      {:else}
        <p class="calm">
          Chưa có đề xuất nào cần sếp duyệt. Khi đủ căn cứ, em sẽ đề xuất ở đây; em không tự đổi kế hoạch lớn khi chưa có sếp đồng ý.
        </p>
      {/if}

      {#if lists.history.length}
        <details class="hist" bind:open={proposalsOpen}>
          <summary>Lịch sử đề xuất ({lists.history.length})</summary>
          <ul class="hist-list">
            {#each lists.history as h (h.id)}
              <li>
                <div class="row between">
                  <strong>{h.title}</strong>
                  <span class="badge" class:ok={h.status === 'accepted' || h.status === 'evaluated'}>{proposalStatusLabel(h.status)}</span>
                </div>
                <p class="muted small">
                  {#if h.change}{changeSummary(h.change)}{/if}
                  {#if h.decided_at || h.created_at}{' · '}{day(h.decided_at ?? h.created_at)}{/if}
                </p>
                {#if h.evaluation}
                  <p class="verdict v-{h.evaluation.verdict}"><strong>{verdictLine(h.evaluation.verdict)}</strong>{#if h.evaluation.text}{'. '}{h.evaluation.text}{/if}</p>
                {/if}
              </li>
            {/each}
          </ul>
        </details>
      {/if}
    </section>

    <!-- 3. Tổng kết tuần. -->
    <section class="card" aria-labelledby="co-week" data-ai-fresh>
      <div class="row between head-row">
        <h2 id="co-week">Tổng kết tuần</h2>
        <span class="row">
          {#if report && weekLabel(report.week_start)}<span class="muted small">{weekLabel(report.week_start)}</span>{/if}
          {#if report}<OriginBadge origin="ai" />{/if}
        </span>
      </div>
      {#if weekly === undefined}
        <div class="skeleton" style="height: 120px; border-radius: 12px" aria-busy="true" aria-label="Đang tải"></div>
      {:else if report}
        {#if report.headline}<p class="headline">{report.headline}</p>{/if}
        {#if report.metrics?.length}
          <ul class="metrics">
            {#each report.metrics as m (m.key)}
              {@const ch = metricChange(m)}
              <li>
                <span class="m-label muted small">{m.label}</span>
                <span class="m-val"><span class="prev">{formatMetric(m.prev, m.unit)}</span><span class="arrow" aria-hidden="true">→</span><strong>{formatMetric(m.cur, m.unit)}</strong></span>
                {#if ch.text}<span class="chg {ch.tone}">{ch.text}</span>{/if}
              </li>
            {/each}
          </ul>
        {/if}
        <div class="wk-cols">
          {#if report.wins?.length}
            <div>
              <p class="eyebrow">Điều sếp làm tốt</p>
              <ul class="bul">{#each report.wins as w (w)}<li>{w}</li>{/each}</ul>
            </div>
          {/if}
          {#if report.focus?.length}
            <div>
              <p class="eyebrow">Tuần tới nên tập trung</p>
              <ul class="bul">{#each report.focus as f (f)}<li>{f}</li>{/each}</ul>
            </div>
          {/if}
        </div>
        {#if report.strategy}
          <div class="strategy"><p class="eyebrow">Chiến lược</p><p>{report.strategy}</p></div>
        {/if}
        {#if report.review_of_previous}
          {@const rv2 = report.review_of_previous}
          <p class="verdict v-{rv2.verdict}">
            <strong>{verdictLine(rv2.verdict)}</strong>{#if rv2.proposal_title}{' '}(“{rv2.proposal_title}”){/if}{#if rv2.text}{'. '}{rv2.text}{/if}
          </p>
        {/if}
      {:else}
        <p class="calm">{weekly?.needs ?? 'Em sẽ tổng kết tuần khi có đủ ngày học trong tuần.'}</p>
      {/if}
    </section>

    <!-- 4. Em đã nhận thấy. -->
    <section class="card" aria-labelledby="co-ins" data-ai-fresh>
      <div class="row between head-row">
        <h2 id="co-ins">Em đã nhận thấy</h2>
        {#if items.length}<OriginBadge origin="ai" />{/if}
      </div>
      {#if insights === undefined}
        <div class="skeleton" style="height: 100px; border-radius: 12px" aria-busy="true" aria-label="Đang tải"></div>
      {:else if items.length}
        <ol class="tl">
          {#each items as it (it.id)}
            <li class="tl-item k-{it.kind}">
              <i class="tl-dot" aria-hidden="true"></i>
              <div class="tl-main">
                <div class="tl-meta">
                  <span class="kind">{insightKind(it.kind)}</span>
                  {#if freshIds.includes(it.id)}<span class="badge warn">Mới</span>{/if}
                  <span class="faint small">{day(it.created_at)}{#if insightEvent(it.event)}{' · '}{insightEvent(it.event)}{/if}</span>
                </div>
                <p class="tl-text">{it.text}</p>
                {#if it.evidence?.length}
                  <details class="ev-d">
                    <summary>Căn cứ ({it.evidence.length})</summary>
                    <ul>
                      {#each it.evidence as e (e.label + e.value)}
                        <li><span class="muted">{e.label}</span><strong>{e.value}</strong></li>
                      {/each}
                    </ul>
                  </details>
                {/if}
              </div>
            </li>
          {/each}
        </ol>
      {:else}
        <p class="calm">Em chưa có nhận định nào. Em chỉ nói khi đã có đủ số liệu làm căn cứ, nên sếp học thêm một thời gian nhé.</p>
      {/if}
    </section>
  </div>

  <!-- 5. Em nhớ gì về sếp. -->
  <aside class="card mem" aria-labelledby="co-mem">
    <div class="row between head-row">
      <h2 id="co-mem">Em nhớ gì về sếp</h2>
      {#if memory?.profile}<OriginBadge origin="ai" />{/if}
    </div>
    {#if memory === undefined}
      <div class="skeleton" style="height: 140px; border-radius: 12px" aria-busy="true" aria-label="Đang tải"></div>
    {:else if memory?.profile}
      {@const pr = memory.profile}
      {#if pr.goal_text}
        <div class="m-block">
          <p class="eyebrow">Mục tiêu</p>
          <p class="m-goal">{pr.goal_text}</p>
        </div>
      {/if}
      {#each sections as g (g.key)}
        <div class="m-block">
          <p class="eyebrow">{g.title}</p>
          <ul class="m-list">
            {#each g.items as m (m.text)}
              <li>
                <span>{m.text}</span>
                {#if m.evidence}<span class="m-ev muted small">Căn cứ: {m.evidence}</span>{/if}
              </li>
            {/each}
          </ul>
        </div>
      {/each}
      {#if pr.current_strategy}
        <div class="m-block">
          <p class="eyebrow">Chiến lược hiện tại</p>
          <p>{pr.current_strategy}</p>
        </div>
      {/if}
      {#if !pr.goal_text && !sections.length && !pr.current_strategy}
        <p class="calm">Em chưa ghi nhớ điều gì có đủ căn cứ.</p>
      {/if}
      {#if pr.updated_at}<p class="faint small">Cập nhật {when(pr.updated_at)}</p>{/if}
    {:else}
      <p class="calm">{memory?.needs ?? 'Khi sếp học thêm, em sẽ ghi nhớ điểm mạnh, điểm cần chú ý và cách học hợp với sếp ở đây.'}</p>
    {/if}
  </aside>
</div>

<!-- 6. Kỹ thuật nằm ở màn riêng (Quản trị AI); ở đây chỉ còn một thẻ dẫn sang, kèm tình trạng kết nối. -->
<a class="card admin-link" href="#/ai-admin">
  <span class="al-main">
    <strong>Quản trị AI</strong>
    <span class="muted small">kết nối, hàng đợi việc nền, mô hình AI, soạn hàng loạt, thống kê theo loại việc</span>
  </span>
  {#if health}
    <span class="al-state" class:on={health.configured && health.ok} class:bad={health.configured && !health.ok}>
      <span class="dot" aria-hidden="true"></span>{!health.configured ? 'chưa kết nối' : health.ok ? 'đã kết nối' : 'không phản hồi'}
    </span>
  {/if}
  {#if prep.retry}<span class="badge warn">{prep.retry} việc cần thử lại</span>{/if}
  <span class="al-go" aria-hidden="true">›</span>
</a>

<style>
  /* ---- Đầu trang: quả cầu + lời Coach + ba chỉ số ---- */
  .co-head {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 16px 20px;
    align-items: start;
    margin-bottom: 20px;
    padding: 20px;
    border-radius: var(--radius-lg);
    border-color: color-mix(in srgb, var(--theme) 16%, var(--line));
    background:
      radial-gradient(60% 120% at 0% 0%, color-mix(in srgb, var(--accent) 17%, transparent), transparent 60%),
      linear-gradient(180deg, #fff, var(--surface-2));
    box-shadow: var(--shadow);
  }
  .co-orb {
    padding-top: 2px;
  }
  .co-body {
    min-width: 0;
    display: grid;
    gap: 8px;
    justify-items: start;
  }
  .co-body h1 {
    margin: 0;
    font-size: var(--fs-2xl);
    letter-spacing: -0.025em;
    line-height: 1.1;
  }
  .co-sub {
    margin: -4px 0 4px;
    color: var(--muted);
    font-size: var(--fs-md);
  }
  .co-title {
    margin: 4px 0 0;
    font-weight: 750;
    font-size: var(--fs-lg);
    letter-spacing: -0.01em;
  }
  .co-text {
    margin: 0;
    max-width: 62ch;
    font-size: var(--fs-md);
    line-height: 1.55;
  }
  .co-mark {
    margin: 0;
  }
  .co-sk {
    display: grid;
    gap: 8px;
    width: 100%;
    max-width: 420px;
  }
  .chips-ev {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin: 2px 0 0;
    padding: 0;
    list-style: none;
  }
  .chips-ev li {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 6px;
    padding: 5px 12px;
    border-radius: 999px;
    background: var(--theme-soft);
    font-size: var(--fs-sm);
  }
  .chips-ev strong {
    color: var(--theme-ink);
  }
  .calm {
    margin: 0;
    max-width: 62ch;
    padding: 10px 14px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    border: 1px solid var(--line);
    color: var(--muted);
  }
  .co-head .calm {
    background: color-mix(in srgb, var(--card) 70%, transparent);
  }
  .co-stats {
    display: grid;
    grid-template-columns: repeat(var(--n), minmax(0, 1fr));
    gap: 8px;
    width: 100%;
    max-width: min(100%, calc(var(--n) * 190px));
    margin: 6px 0 0;
  }
  .co-stat {
    display: grid;
    gap: 0;
    align-content: start;
    padding: 10px 12px;
    border-radius: 14px;
    background: color-mix(in srgb, var(--card) 80%, transparent);
    border: 1px solid var(--line);
  }
  .co-stat dd,
  .co-stat dt {
    margin: 0;
  }
  .co-stat .num {
    order: 1;
    font-size: var(--fs-2xl);
    line-height: 1.1;
    font-weight: 750;
    letter-spacing: -0.03em;
    font-variant-numeric: tabular-nums;
    color: var(--theme-ink);
  }
  .co-stat dt {
    order: 2;
    font-size: var(--fs-xs);
    line-height: 1.3;
    color: var(--muted);
    font-weight: 600;
  }
  .co-stat .sub {
    order: 3;
    font-size: var(--fs-xs);
    color: var(--faint);
  }
  .co-go {
    margin-top: 4px;
  }
  @media (max-width: 479.98px) {
    .co-head {
      grid-template-columns: 1fr;
      padding: 18px;
    }
    .co-go {
      width: 100%;
    }
    .co-stat .num {
      font-size: var(--fs-xl);
    }
  }
  @media (min-width: 768px) {
    .co-head {
      gap: 20px 26px;
      padding: 28px 30px;
    }
    .co-body h1 {
      font-size: var(--fs-3xl);
    }
  }
  .co-grid {
    margin-bottom: 20px;
  }

  /* ---- Đề xuất ---- */
  .prop {
    display: grid;
    gap: 12px;
    padding: 16px;
    border-radius: var(--radius);
    background: var(--surface-2);
    border: 1px solid color-mix(in srgb, var(--theme) 20%, var(--line));
  }
  .prop.settled {
    border-color: var(--line);
  }
  .prop-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }
  .prop h3 {
    margin: 0;
    font-size: var(--fs-lg);
    letter-spacing: -0.01em;
  }
  .rationale {
    margin: 0;
    color: var(--muted);
  }
  .method {
    margin: 0;
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--card);
    border: 1px solid var(--line);
    font-weight: 600;
  }
  .method .eyebrow {
    display: block;
  }
  .evid .eyebrow {
    margin-bottom: 6px;
  }
  .evid ul,
  .ev-d ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 2px;
  }
  .evid li,
  .ev-d li {
    display: flex;
    justify-content: space-between;
    gap: 4px 16px;
    flex-wrap: wrap;
    padding: 6px 0;
    border-top: 1px solid var(--line);
    font-size: var(--fs-sm);
  }
  .evid li:first-child,
  .ev-d li:first-child {
    border-top: 0;
  }
  .dur {
    margin: 0;
  }
  .prop .actions .btn {
    flex: 1 1 180px;
  }
  .settled-note {
    margin: 0;
    padding: 10px 14px;
    border-radius: var(--radius-sm);
    background: var(--card);
    border: 1px solid var(--line);
    color: var(--muted);
  }
  .settled-note.ok {
    background: var(--theme-soft);
    border-color: transparent;
    color: var(--theme-ink);
  }
  .hist {
    margin-top: 16px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }
  .hist summary {
    cursor: pointer;
    min-height: 32px;
    font-weight: 600;
    color: var(--muted);
  }
  .hist-list {
    list-style: none;
    margin: 6px 0 0;
    padding: 0;
  }
  .hist-list li {
    padding: 12px 0;
    border-top: 1px solid var(--line);
  }
  .hist-list li:first-child {
    border-top: 0;
  }
  .hist-list p {
    margin: 2px 0 0;
  }
  .verdict {
    margin: 8px 0 0;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    border-left: 4px solid var(--faint);
    font-size: var(--fs-sm);
  }
  .verdict.v-worked {
    background: var(--theme-soft);
    border-left-color: var(--theme);
  }
  .verdict.v-no_effect {
    background: var(--danger-soft);
    border-left-color: var(--danger);
  }
  .verdict.v-mixed,
  .verdict.v-too_early {
    background: var(--warn-soft);
    border-left-color: var(--warn);
  }

  /* ---- Tổng kết tuần ---- */
  .headline {
    margin: 0 0 12px;
    font-size: var(--fs-lg);
    font-weight: 700;
    letter-spacing: -0.01em;
  }
  .metrics {
    list-style: none;
    margin: 0 0 16px;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 128px), 1fr));
    gap: 10px;
  }
  .metrics li {
    display: grid;
    gap: 2px;
    align-content: start;
    padding: 10px 12px;
    border-radius: 14px;
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .m-val {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 6px;
    font-variant-numeric: tabular-nums;
  }
  .m-val strong {
    font-size: var(--fs-xl);
    letter-spacing: -0.02em;
    color: var(--theme-ink);
  }
  .m-val .prev {
    color: var(--faint);
    font-size: var(--fs-sm);
  }
  .m-val .arrow {
    color: var(--faint);
    font-size: var(--fs-sm);
  }
  .chg {
    font-size: var(--fs-xs);
    font-weight: 700;
  }
  .chg.good {
    color: var(--theme-ink);
  }
  .chg.bad {
    color: var(--danger);
  }
  .chg.flat {
    color: var(--faint);
  }
  .wk-cols {
    display: grid;
    gap: 14px 24px;
  }
  @media (min-width: 768px) {
    .wk-cols {
      grid-template-columns: repeat(2, minmax(0, 1fr));
    }
  }
  .bul {
    margin: 0;
    padding-left: 18px;
    display: grid;
    gap: 4px;
  }
  .strategy {
    margin-top: 14px;
  }
  .strategy p:last-child {
    margin: 0;
  }

  /* ---- Nhận định: dòng thời gian ---- */
  .tl {
    list-style: none;
    margin: 0;
    padding: 0;
    position: relative;
  }
  .tl-item {
    --k: var(--faint);
    position: relative;
    display: grid;
    grid-template-columns: 18px minmax(0, 1fr);
    gap: 0 12px;
    padding-bottom: 18px;
  }
  .tl-item:last-child {
    padding-bottom: 0;
  }
  .tl-item::before {
    content: '';
    position: absolute;
    left: 8px;
    top: 18px;
    bottom: 0;
    width: 2px;
    background: var(--line);
  }
  .tl-item:last-child::before {
    display: none;
  }
  .tl-item.k-strength,
  .tl-item.k-progress {
    --k: var(--theme);
  }
  .tl-item.k-weakness {
    --k: var(--warn);
  }
  .tl-item.k-habit {
    --k: #2c6fb3;
  }
  .tl-item.k-method {
    --k: #7a5bb0;
  }
  .tl-dot {
    width: 14px;
    height: 14px;
    margin: 4px 2px 0;
    border-radius: 50%;
    background: var(--k);
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--k) 16%, transparent);
  }
  .tl-meta {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 10px;
  }
  .kind {
    font-size: var(--fs-xs);
    font-weight: 750;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--k);
  }
  .tl-text {
    margin: 2px 0 4px;
  }
  .ev-d summary {
    cursor: pointer;
    min-height: 32px;
    display: flex;
    align-items: center;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--muted);
  }
  .ev-d ul {
    margin-top: 4px;
    padding: 4px 12px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }

  /* ---- Trí nhớ ---- */
  .mem {
    align-self: start;
  }
  .m-block + .m-block {
    margin-top: 16px;
  }
  .m-goal {
    margin: 0;
    font-weight: 700;
    font-size: var(--fs-lg);
  }
  .m-list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 10px;
  }
  .m-list li {
    display: grid;
    gap: 1px;
    padding-left: 12px;
    border-left: 3px solid var(--line-strong);
  }
  .m-block p:last-child {
    margin-bottom: 0;
  }

  /* ---- Thẻ dẫn sang Quản trị AI ---- */
  .admin-link {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 14px;
    margin-top: 8px;
    color: inherit;
    text-decoration: none;
  }
  .al-main {
    flex: 1 1 240px;
    min-width: 0;
    display: grid;
    gap: 2px;
  }
  .al-state {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--muted);
  }
  .al-state .dot {
    width: 9px;
    height: 9px;
    border-radius: 50%;
    background: var(--faint);
  }
  .al-state.on {
    color: var(--theme-ink);
  }
  .al-state.on .dot {
    background: var(--theme);
  }
  .al-state.bad {
    color: var(--danger);
  }
  .al-state.bad .dot {
    background: var(--danger);
  }
  .al-go {
    font-size: 1.4rem;
    color: var(--muted);
  }
  @media (hover: hover) {
    .admin-link:hover .al-go {
      color: var(--theme);
    }
  }
  /* Ô lưới không co hẹp hơn nội dung. */
  .stack-lg > :global(*),
  .stack > :global(*) {
    min-width: 0;
  }
  .head-row {
    margin-bottom: 14px;
  }
  .head-row h2 {
    margin: 0;
  }
</style>

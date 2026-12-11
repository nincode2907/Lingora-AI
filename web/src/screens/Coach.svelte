<script>
  /**
   * Lingora Coach (#/coach, #/ai). Người đồng hành đi trước, phần kỹ thuật đi sau:
   *   1. Đầu trang: quả cầu, lời của Coach hôm nay, ba chỉ số thật.
   *   2. Đề xuất chờ duyệt (áp dụng hoặc giữ nguyên), lịch sử thu gọn kèm đánh giá.
   *   3. Tổng kết tuần.  4. Em đã nhận thấy (nhận định kèm căn cứ).  5. Em nhớ gì về sếp.
   *   6. «Kỹ thuật» (thu gọn): kết nối, việc nền, hàng đợi, mô hình AI.
   * Mọi lệnh GET của Coach chỉ đọc kết quả đã lưu; server chưa có (404) thì mục đó hiện lời giải thích, không vỡ trang.
   */
  import { onMount, tick } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import OriginBadge from '../components/OriginBadge.svelte';
  import CoachOrb from '../components/CoachOrb.svelte';
  import MixBars from '../components/MixBars.svelte';
  import GrammarBatch from '../components/GrammarBatch.svelte';
  import {
    REASONING_HINTS,
    STATUS_LABELS,
    canRetry,
    formatDuration,
    groupByKind,
    kindLabel,
    modelLine,
    overridesByKind,
    modelsByKind,
    settingsPayload,
    statusLabel,
    summarizeJob,
    plainReason,
    isPreparing,
    preparingSummary,
  } from '../coach.js';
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

  let { status = '' } = $props();

  /** Tự làm mới hàng đợi và kết nối khi đang mở màn. */
  const REFRESH_MS = 10_000;

  const jobsPath = (s) => `/ai/jobs${s ? `?status=${encodeURIComponent(s)}` : ''}`;
  // Có số cũ trong bộ nhớ thì hiện ngay, không phát lại hiệu ứng vào màn.
  const cachedJobs = peek(jobsPath(status));
  const cachedSettings = peek('/ai/settings');
  const rv = cachedJobs ? '' : 'reveal';

  let health = $state(peek('/ai/health') ?? null);
  // jobs: mọi việc gần nhất (cho phần lời thường); listed: danh sách đã lọc theo trạng thái (cho chi tiết kỹ thuật).
  const cachedAll = peek(jobsPath(''));
  let jobs = $state(cachedAll ?? cachedJobs ?? null);
  let listed = $state(cachedJobs ?? null);
  let checking = $state(false);
  let checkedAt = $state(0);
  let options = $state(null);
  let model = $state('');
  let reasoning = $state('');
  let byKind = $state({});
  // Model riêng theo loại việc ('' = theo model chung).
  let modelByKind = $state({});
  let error = $state('');
  let queueError = $state('');
  let notice = $state('');
  let saving = $state(false);
  // «Kỹ thuật» thu gọn; mở sẵn khi vào thẳng từ đường dẫn có lọc trạng thái (#/ai/failed).
  let techOpen = $state(false);
  let retrying = $state(0);
  // Danh sách dài thì chỉ hiện một phần đầu, bấm để hiện thêm.
  const PAGE = 8;
  let shown = $state(PAGE);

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

  /** Bộ lọc: mã trạng thái rỗng là «Tất cả». */
  const filters = [
    ['', 'Tất cả'],
    ['pending', STATUS_LABELS.pending],
    ['running', STATUS_LABELS.running],
    ['done', STATUS_LABELS.done],
    ['failed', STATUS_LABELS.failed],
  ];

  /** Chỉ nhận kết quả của lần tải mới nhất (đổi bộ lọc nhanh không để kết quả cũ đè lên). */
  let loadSeq = 0;
  let wasRunning = false;

  async function loadQueue() {
    const seq = ++loadSeq;
    try {
      const [h, all, part] = await Promise.all([
        api.aiHealth(),
        api.aiJobs(''),
        status ? api.aiJobs(status) : Promise.resolve(null),
      ]);
      if (seq !== loadSeq) return;
      health = h;
      jobs = all;
      listed = part ?? all;
      queueError = '';
      // Việc Coach vừa chạy xong thì tải lại phần người đồng hành để thấy kết quả mới.
      const running = runningCoachJobs(all).length > 0;
      if (wasRunning && !running) loadCoach();
      wasRunning = running;
    } catch (e) {
      if (seq !== loadSeq) return;
      queueError = e.message;
    }
  }

  // Bấm «Kiểm tra lại kết nối»: chỉ hỏi /health (codex-server báo còn sống hay không), không gọi model.
  async function recheck() {
    checking = true;
    queueError = '';
    try {
      const [h] = await Promise.all([api.aiHealth(), new Promise((r) => setTimeout(r, 500))]);
      health = h;
      checkedAt = Date.now();
    } catch (e) {
      queueError = e.message;
    } finally {
      checking = false;
    }
  }

  function applySettings(view) {
    options = view;
    model = view.settings.model;
    reasoning = view.settings.reasoning;
    const loaded = overridesByKind(view.settings);
    const loadedModels = modelsByKind(view.settings);
    const all = {};
    const allModels = {};
    for (const k of view.kinds) {
      all[k] = loaded[k] ?? '';
      allModels[k] = loadedModels[k] ?? '';
    }
    byKind = all;
    modelByKind = allModels;
  }

  if (cachedSettings) applySettings(cachedSettings);

  // Đổi bộ lọc chỉ tải lại danh sách việc; màn hình giữ nguyên nên bản nháp cài đặt chưa lưu không mất.
  $effect(() => {
    status;
    shown = PAGE;
    loadQueue();
    if (status) techOpen = true;
  });

  onMount(() => {
    loadCoach();
    api.aiSettings().then(applySettings, (e) => (error = e.message));
    const timer = setInterval(loadQueue, REFRESH_MS);
    return () => clearInterval(timer);
  });

  async function save() {
    saving = true;
    error = '';
    notice = '';
    try {
      applySettings(await api.saveAiSettings(settingsPayload(model, reasoning, byKind, modelByKind)));
      notice = 'Đã lưu. Việc chạy sau dùng cài đặt mới; việc đã xong giữ nguyên (bấm “Soạn lại” ở từng mục nếu muốn soạn lại).';
    } catch (e) {
      error = e.message;
    } finally {
      saving = false;
    }
  }

  async function retry(id) {
    retrying = id;
    error = '';
    try {
      await api.retryJob(id);
      await loadQueue();
    } catch (e) {
      error = e.message;
    } finally {
      retrying = 0;
    }
  }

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

  // ---- Việc nền (phần Kỹ thuật) ----
  const preparing = $derived((jobs?.recent ?? []).filter(isPreparing));
  const needRetry = $derived((jobs?.recent ?? []).filter(canRetry));
  const doneJobs = $derived((jobs?.recent ?? []).filter((j) => j.status === 'done'));
  const prep = $derived(preparingSummary(jobs));
  // Gom việc đang chuẩn bị theo loại: «Soạn nghĩa… · 3 việc».
  const preparingGroups = $derived(groupPlain(preparing));
  function groupPlain(list) {
    const m = new Map();
    for (const j of list) {
      const t = summarizeJob(j);
      const g = m.get(t) ?? { title: t, n: 0, running: 0 };
      g.n += 1;
      if (j.status === 'running') g.running += 1;
      m.set(t, g);
    }
    return [...m.values()];
  }
  let doneShown = $state(5);
  const customCount = $derived(
    Object.keys(byKind).filter((k) => byKind[k] || modelByKind[k]).length,
  );
  const filterIndex = $derived(Math.max(0, filters.findIndex(([code]) => code === status)));
  const countOf = (code) => (jobs ? (code ? jobs.counts[code] : Object.values(jobs.counts).reduce((a, b) => a + b, 0)) : 0);
  // Màu huy hiệu theo trạng thái việc.
  const badgeOf = (st) => (st === 'done' ? 'ok' : st === 'failed' ? 'bad' : st === 'running' ? 'run' : '');
</script>

{#if error}<p class="error">{error}</p>{/if}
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
    <section class="card" aria-labelledby="co-week">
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
    <section class="card" aria-labelledby="co-ins">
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

<!-- 6. Kỹ thuật: thu gọn mặc định. Mọi thứ kỹ thuật của màn này nằm ở đây. -->
<details class="tech card" bind:open={techOpen}>
  <summary>
    <span>Kỹ thuật</span>
    <span class="muted small">kết nối, việc nền, hàng đợi, mô hình AI, cấu hình máy chủ</span>
    {#if prep.retry}<span class="badge warn">{prep.retry} việc cần thử lại</span>{/if}
  </summary>

  <div class="tech-body">
    <!-- Kết nối: một câu nói rõ tình trạng, một nút kiểm tra lại (chỉ ping codex-server, không gọi model). -->
    <section class="conn" aria-live="polite" aria-label="Kết nối">
      <div class="conn-main">
        {#if !health}
          <span class="skeleton pill-sk" aria-label="Đang kiểm tra kết nối"></span>
        {:else if !health.configured}
          <span class="pill off"><span class="dot"></span>{brand.features.coach} chưa kết nối</span>
        {:else if health.ok}
          <span class="pill on"><span class="dot"></span>{brand.features.coach} đã kết nối</span>
        {:else}
          <span class="pill bad"><span class="dot"></span>{brand.features.coach} không phản hồi</span>
        {/if}
        {#if health}
          <p class="conn-text">
            {#if !health.configured}
              Máy chủ chưa được nối với dịch vụ AI. Các việc soạn nội dung vẫn được xếp hàng và chờ sẵn; ôn tập, học từ đã có vẫn dùng bình thường.
            {:else if health.ok}
              Sẵn sàng làm việc ngầm.
              {#if (health.active_requests ?? 0) + (health.queued_requests ?? 0) > 0}
                Dịch vụ AI đang bận với {health.active_requests ?? 0} yêu cầu và {health.queued_requests ?? 0} đang chờ (dùng chung với các app khác).
              {/if}
            {:else}
              Dịch vụ AI hiện không trả lời. Việc soạn nội dung được giữ lại và tự thử lại sau khoảng 15 phút.
            {/if}
          </p>
        {/if}
      </div>
      <div class="conn-act">
        <button class="btn" type="button" disabled={checking} onclick={recheck}>
          {#if checking}<span class="spin" aria-hidden="true"></span>Đang kiểm tra…{:else}Kiểm tra lại kết nối{/if}
        </button>
        {#if checkedAt && !checking}<span class="faint small" role="status">Vừa kiểm tra xong</span>{/if}
      </div>
    </section>

    <div class="layout-main-side main-grid">
      <div class="stack-lg">
        <section class="panel {rv}" aria-labelledby="c-prep">
          <div class="row between head-row">
            <h3 id="c-prep">Coach đang chuẩn bị{#if jobs}{' · '}{prep.preparing} việc{/if}</h3>
          </div>
          {#if !jobs}
            <div class="stack" aria-busy="true" aria-label="Đang tải">
              {#each [0, 1] as n (n)}
                <div class="skeleton" style="height: 52px; border-radius: 12px"></div>
              {/each}
            </div>
          {:else if preparingGroups.length}
            {#if health && !health.ok}
              <p class="muted small lead">Các việc này đang chờ {brand.features.coach} kết nối; có kết nối là chạy ngay, không cần làm gì thêm.</p>
            {/if}
            <ul class="list plain">
              {#each preparingGroups as g (g.title)}
                <li>
                  <span class="what">{g.title}</span>
                  <span class="badge" class:run={g.running > 0}>{#if g.running}<span class="spark"></span>{/if}{g.n} việc{g.running ? `, ${g.running} đang chạy` : ' đang chờ'}</span>
                </li>
              {/each}
            </ul>
            {#if prep.others > 0}
              <p class="muted small more-note">Còn {prep.others} việc khác trong hàng đợi.</p>
            {/if}
          {:else}
            <p class="muted">Hiện không có việc nào đang chờ. Khi sếp tạo bài, thêm tài liệu hay vào một chữ mới, các việc soạn sẽ hiện ở đây.</p>
          {/if}
        </section>

        <GrammarBatch />

        {#if needRetry.length}
          <section class="panel retry-card {rv}" aria-labelledby="c-retry">
            <div class="row between head-row">
              <h3 id="c-retry">Cần thử lại</h3>
              <span class="badge warn">{needRetry.length} việc</span>
            </div>
            <ul class="list plain">
              {#each needRetry as j (j.id)}
                <li class="retry-item">
                  <div class="rt">
                    <span class="what">{summarizeJob(j)} <span class="badge warn">{statusLabel(j).toLowerCase()}</span></span>
                    <span class="muted small">{plainReason(j)}{#if j.attempts > 1}{' '}Đã thử {j.attempts} lần.{/if}</span>
                  </div>
                  <button class="btn soft sm" type="button" disabled={retrying === j.id} onclick={() => retry(j.id)}>
                    {retrying === j.id ? 'Đang đặt lại…' : 'Thử lại'}
                  </button>
                </li>
              {/each}
            </ul>
          </section>
        {/if}

        <section class="panel {rv}" aria-labelledby="c-done">
          <div class="row between head-row">
            <h3 id="c-done">Đã soạn xong</h3>
            {#if jobs}<span class="muted small">{jobs.counts.done} việc</span>{/if}
          </div>
          {#if !jobs}
            <div class="skeleton" style="height: 52px; border-radius: 12px" aria-busy="true"></div>
          {:else if doneJobs.length}
            <ul class="list plain">
              {#each doneJobs.slice(0, doneShown) as j (j.id)}
                <li>
                  <span class="what">{summarizeJob(j)}</span>
                  <span class="faint small when">{when(j.finished_at ?? j.updated_at)}</span>
                </li>
              {/each}
            </ul>
            {#if doneJobs.length > doneShown}
              <div class="more">
                <button class="btn soft sm" type="button" onclick={() => (doneShown += 5)}>Hiện thêm</button>
              </div>
            {/if}
          {:else}
            <p class="muted">Chưa có việc nào xong.</p>
          {/if}
        </section>
      </div>

      <!-- Cột phụ: Coach làm gì cho sếp. -->
      <aside class="panel about {rv}" aria-labelledby="c-about">
        <h3 id="c-about">Coach làm gì cho sếp</h3>
        <ul class="what-list">
          <li><strong>Nhận định và đề xuất</strong><span>Nhìn lại buổi học và tuần học, chỉ nói khi có số liệu làm căn cứ; đổi kế hoạch lớn phải chờ sếp duyệt.</span></li>
          <li><strong>Từ vựng</strong><span>Nghĩa tiếng Việt, âm Hán Việt, câu ví dụ.</span></li>
          <li><strong>Kanji</strong><span>Nghĩa và mẹo nhớ (đánh dấu rõ “AI”, sếp sửa được).</span></li>
          <li><strong>Ngữ pháp</strong><span>Giải thích, bài tập, so sánh các mẫu dễ nhầm.</span></li>
          <li><strong>Tài liệu và đọc hiểu</strong><span>Rút từ, mẫu từ tài liệu của sếp; viết bài đọc.</span></li>
        </ul>
        <p class="muted small">
          Mọi thứ Coach viết đều được dán nhãn “AI” và bản sếp tự sửa luôn được giữ. Coach chạy ở nền, không có nút gọi AI mỗi lần bấm.
        </p>
      </aside>
    </div>

    <div class="tech-grid">
      <section aria-labelledby="t-queue">
        <div class="row between head-row">
          <h3 id="t-queue">Hàng đợi việc</h3>
          {#if listed}<span class="muted small">{listed.recent.length} việc đang hiện</span>{/if}
        </div>

        <div class="seg" role="tablist" aria-label="Lọc theo trạng thái" style="--n: {filters.length}; --w: {1 / filters.length}; --idx: {filterIndex}">
          {#each filters as [code, label] (code)}
            <a
              role="tab"
              aria-selected={code === status}
              class:on={code === status}
              class:danger={code === 'failed' && jobs && jobs.counts.failed > 0}
              href={code ? `#/ai/${code}` : '#/ai'}
            >
              <strong>{jobs ? countOf(code) : '–'}</strong>
              <span>{label}</span>
            </a>
          {/each}
        </div>

        {#if !listed}
          <div class="stack" aria-busy="true" aria-label="Đang tải">
            {#each [0, 1, 2] as n (n)}
              <div class="skeleton" style="height: 64px; border-radius: 12px"></div>
            {/each}
          </div>
        {:else if listed.recent.length === 0}
          <p class="muted">Không có việc nào{status ? ` ở trạng thái “${STATUS_LABELS[status]}”` : ''}.</p>
        {:else}
          <ul class="list jobs">
            {#each listed.recent.slice(0, shown) as j (j.id)}
              <li class="job">
                <div class="row between">
                  <strong>{kindLabel(j.kind)}</strong>
                  <span class="badge {badgeOf(j.status)}">{#if j.status === 'running'}<span class="spark"></span>{/if}{statusLabel(j)}</span>
                </div>
                <p class="muted small meta">
                  #{j.id} · <span class="mono">{j.input_key}</span> · {when(j.updated_at)}
                  {#if j.attempts > 1}· thử {j.attempts} lần{/if}
                </p>
                {#if modelLine(j) || j.duration_ms !== null}
                  <p class="small meta">
                    {#if modelLine(j)}<span class="mono">{modelLine(j)}</span>{:else}<span class="muted">chưa ghi mô hình AI</span>{/if}
                    · {formatDuration(j.duration_ms)}
                  </p>
                {/if}
                {#if j.error}
                  <details class="err">
                    <summary>{j.error.length > 90 ? `${j.error.slice(0, 90)}…` : j.error}</summary>
                    <p class="small">{j.error}</p>
                  </details>
                {/if}
                {#if canRetry(j)}
                  <button class="btn soft sm" type="button" disabled={retrying === j.id} onclick={() => retry(j.id)}>
                    {retrying === j.id ? 'Đang đặt lại…' : 'Thử lại'}
                  </button>
                {/if}
              </li>
            {/each}
          </ul>
          {#if listed.recent.length > shown}
            <div class="more">
              <button class="btn soft sm" type="button" onclick={() => (shown += PAGE)}>Hiện thêm {Math.min(PAGE, listed.recent.length - shown)} việc</button>
            </div>
          {/if}

          <details class="by-kind">
            <summary>Theo loại việc</summary>
            <div class="table-wrap">
              <table>
                <thead>
                  <tr><th>Loại việc</th><th class="num">Xong</th><th class="num">Lỗi</th><th class="num">Thời gian TB</th></tr>
                </thead>
                <tbody>
                  {#each groupByKind(listed.recent) as g (g.kind)}
                    <tr>
                      <td>{kindLabel(g.kind)}</td>
                      <td class="num">{g.done}/{g.total}</td>
                      <td class="num">{g.failed}</td>
                      <td class="num">{formatDuration(g.avgMs)}</td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
          </details>
        {/if}
      </section>

      <div class="tech-side">
        {#if options}
          <section class="settings" aria-labelledby="t-set">
            <h3 id="t-set">Mô hình AI và mức suy luận</h3>
            <div class="stack">
              <div class="field">
                <label for="model">Mô hình AI</label>
                <select id="model" bind:value={model}>
                  {#each options.models as m (m)}
                    <option value={m}>{m}{m === options.default.model ? ' (mặc định)' : ''}</option>
                  {/each}
                </select>
              </div>
              <div class="field">
                <label for="effort">Mức suy luận chung</label>
                <select id="effort" bind:value={reasoning}>
                  {#each options.reasoning_levels as r (r)}
                    <option value={r}>{r} · {REASONING_HINTS[r] ?? ''}{r === options.default.reasoning ? ' (mặc định)' : ''}</option>
                  {/each}
                </select>
              </div>

              <details class="per-kind" open={customCount > 0}>
                <summary>Model và mức suy luận riêng theo loại việc{customCount ? ` (${customCount} loại)` : ''}</summary>
                <p class="muted small">
                  Đặt mức cao hơn cho việc dài (bài đọc, đối chiếu mẫu) nếu kết quả hay sai khuôn. Việc của Coach có sẵn mức riêng:
                  lời hằng ngày dùng model nhẹ, nhóm Unit và tư vấn nhịp cần suy luận hơn, chat dùng model mạnh hơn.
                </p>
                <div class="kinds">
                  {#each options.kinds as k (k)}
                    <div class="field kind">
                      <label for="k-{k}">{kindLabel(k)}</label>
                      <select id="k-{k}" bind:value={byKind[k]}>
                        <option value="">Theo mức chung ({reasoning})</option>
                        {#each options.reasoning_levels as r (r)}
                          <option value={r}>{r}</option>
                        {/each}
                      </select>
                      <select aria-label="Model cho {kindLabel(k)}" bind:value={modelByKind[k]}>
                        <option value="">Theo model chung ({model})</option>
                        {#each options.models as m (m)}
                          <option value={m}>{m}</option>
                        {/each}
                      </select>
                    </div>
                  {/each}
                </div>
              </details>

              <div class="actions save-row">
                <button class="btn primary save" type="button" disabled={saving} onclick={save}>
                  {saving ? 'Đang lưu…' : 'Lưu cài đặt'}
                </button>
              </div>
              {#if notice}<p class="notice small">{notice}</p>{/if}
            </div>
          </section>
        {:else}
          <div class="skeleton" style="height: 220px; border-radius: 12px" aria-busy="true" aria-label="Đang tải"></div>
        {/if}

        <section class="server" aria-labelledby="t-srv">
          <h3 id="t-srv">Cấu hình máy chủ</h3>
          {#if health}
            <dl class="kv">
              <dt>Địa chỉ codex-server</dt>
              <dd>{health.configured ? 'đã đặt' : 'chưa đặt'} (biến <code>CODEX_SERVER_URL</code>)</dd>
              <dt>Trạng thái</dt>
              <dd>{!health.configured ? 'chưa kết nối' : health.ok ? 'đang chạy' : 'không trả lời'}</dd>
              {#if health.configured && health.ok}
                <dt>Yêu cầu đang xử lý / chờ</dt>
                <dd>{health.active_requests ?? 0} / {health.queued_requests ?? 0}</dd>
              {/if}
              {#if health.configured && !health.ok && health.error}
                <dt>Lỗi</dt>
                <dd class="mono">{health.error}</dd>
              {/if}
            </dl>
            {#if !health.configured}
              <p class="muted small">Đặt <code>CODEX_SERVER_URL</code> ở máy chủ thật rồi khởi động lại; bản xem thử không có kết nối này.</p>
            {/if}
          {:else}
            <div class="skeleton" style="height: 60px; border-radius: 12px" aria-busy="true"></div>
          {/if}
        </section>
      </div>
    </div>
  </div>
</details>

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

  /* ---- Kỹ thuật ---- */
  .panel h3 {
    margin: 0 0 12px;
  }
  .head-row h3 {
    margin: 0;
  }
  .tech {
    margin-top: 8px;
  }
  .tech-body {
    display: grid;
    gap: 22px;
  }
  .tech-grid {
    padding-top: 22px;
    border-top: 1px solid var(--line);
  }
  .tech > summary .badge {
    align-self: center;
  }
  .conn {
    margin-bottom: 0;
    padding-top: 18px;
  }

  /* Ô lưới không co hẹp hơn nội dung (bảng rộng): bảng tự cuộn ngang trong .table-wrap. */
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

  /* Kết nối: viên thuốc + câu giải thích bên trái, nút kiểm tra bên phải. */
  .conn {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 14px 20px;
  }
  .conn-main {
    flex: 1 1 320px;
    min-width: 0;
    display: grid;
    justify-items: start;
    gap: 8px;
  }
  .conn-text {
    margin: 0;
    max-width: 64ch;
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .conn-act {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
  }
  .spin {
    width: 16px;
    height: 16px;
    border-radius: 50%;
    border: 2px solid color-mix(in srgb, var(--theme) 25%, transparent);
    border-top-color: var(--theme);
    animation: lg-spin 0.8s linear infinite;
  }
  @keyframes lg-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @media (max-width: 479.98px) {
    .conn-act .btn {
      width: 100%;
    }
  }

  /* Phần lời thường: mỗi hàng một việc, chữ thường to rõ */
  .main-grid {
    margin-bottom: 20px;
  }
  .plain > li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 6px 12px;
  }
  .what {
    flex: 1 1 200px;
    min-width: 0;
    font-weight: 600;
  }
  .when {
    white-space: nowrap;
  }
  .lead {
    margin: 0 0 10px;
  }
  .more-note {
    margin: 10px 0 0;
  }
  .retry-card {
    border-color: color-mix(in srgb, var(--warn) 30%, var(--line));
  }
  .retry-item .rt {
    flex: 1 1 220px;
    min-width: 0;
    display: grid;
    gap: 2px;
  }
  .about h3 {
    margin: 0 0 12px;
  }
  .what-list {
    list-style: none;
    margin: 0 0 12px;
    padding: 0;
    display: grid;
    gap: 12px;
  }
  .what-list li {
    display: grid;
    gap: 1px;
  }
  .what-list span {
    color: var(--muted);
    font-size: var(--fs-sm);
  }

  /* Chi tiết kỹ thuật */
  .tech {
    padding: 0;
  }
  .tech > summary {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 12px;
    min-height: 56px;
    padding: 16px 20px;
    font-weight: 700;
    cursor: pointer;
    list-style-position: inside;
  }
  .tech > summary .small {
    font-weight: 400;
  }
  .tech-body {
    padding: 0 20px 22px;
    border-top: 1px solid var(--line);
  }
  .tech-grid {
    display: grid;
    gap: 28px;
  }
  .tech-side {
    display: grid;
    gap: 24px;
    align-content: start;
  }
  @media (min-width: 1024px) {
    .tech-grid {
      grid-template-columns: minmax(0, 1.4fr) minmax(0, 1fr);
      gap: 36px;
    }
  }
  .kv {
    display: grid;
    grid-template-columns: auto 1fr;
    gap: 6px 14px;
    margin: 0 0 8px;
    font-size: var(--fs-sm);
  }
  .kv dt {
    color: var(--muted);
  }
  .kv dd {
    margin: 0;
    overflow-wrap: anywhere;
  }

  /* Viên thuốc báo tình trạng kết nối. */
  .pill {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 36px;
    padding: 0 14px 0 12px;
    border-radius: 999px;
    font-size: var(--fs-sm);
    font-weight: 600;
    background: var(--surface-2);
    border: 1px solid var(--line);
    color: var(--muted);
  }
  .pill .dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--faint);
  }
  .pill.on {
    background: var(--theme-soft);
    border-color: transparent;
    color: var(--theme-ink);
  }
  .pill.on .dot {
    background: var(--theme);
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--theme) 20%, transparent);
  }
  .pill.bad {
    background: var(--danger-soft);
    border-color: transparent;
    color: var(--danger);
  }
  .pill.bad .dot {
    background: var(--danger);
  }
  .pill-sk {
    display: inline-block;
    width: 190px;
    height: 36px;
    border-radius: 999px;
  }

  /* Bộ lọc phân đoạn: mỗi ô có số việc trên, nhãn dưới. */
  .seg {
    position: relative;
    display: grid;
    grid-template-columns: repeat(var(--n), minmax(0, 1fr));
    padding: 3px;
    margin-bottom: 14px;
    border-radius: 14px;
    background: color-mix(in srgb, var(--line) 80%, #fff);
  }
  .seg::before {
    content: '';
    position: absolute;
    top: 3px;
    bottom: 3px;
    left: 3px;
    width: calc((100% - 6px) * var(--w));
    border-radius: 11px;
    background: var(--card);
    box-shadow: var(--shadow-sm);
    transform: translateX(calc(var(--idx) * 100%));
    transition: transform var(--dur) var(--ease-out);
  }
  .seg a {
    position: relative;
    display: grid;
    justify-items: center;
    align-content: start;
    min-height: 60px;
    padding: 8px 2px 4px;
    border-radius: 11px;
    color: var(--muted);
    text-decoration: none;
    line-height: 1.2;
  }
  .seg a strong {
    font-size: var(--fs-lg);
    font-variant-numeric: tabular-nums;
    color: var(--text);
  }
  .seg a span {
    font-size: var(--fs-xs);
    font-weight: 600;
    text-align: center;
  }
  .more {
    display: flex;
    justify-content: center;
    margin-top: 14px;
  }
  .seg a.on span {
    color: var(--theme-ink);
  }
  .seg a.danger strong {
    color: var(--danger);
  }

  /* Danh sách việc. */
  .jobs {
    margin-top: 4px;
  }
  .job {
    display: grid;
    gap: 2px;
  }
  .meta {
    margin: 0;
    overflow-wrap: anywhere;
  }
  .mono {
    font-family: ui-monospace, SFMono-Regular, Menlo, monospace;
    font-size: 0.85em;
  }
  .badge.run {
    background: var(--theme-soft);
    border-color: transparent;
    color: var(--theme-ink);
  }
  .spark {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--theme);
    animation: lg-pulse 1.4s ease-in-out infinite;
  }
  @keyframes lg-pulse {
    50% {
      opacity: 0.3;
    }
  }
  .err {
    margin-top: 4px;
    color: var(--danger);
    font-size: var(--fs-sm);
    overflow-wrap: anywhere;
  }
  .err summary {
    cursor: pointer;
  }
  .err p {
    margin: 4px 0 0;
  }
  .job .btn {
    justify-self: start;
    margin-top: 8px;
  }
  .by-kind {
    margin-top: 16px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }
  .by-kind summary {
    cursor: pointer;
    min-height: 32px;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--muted);
  }
  .by-kind .table-wrap {
    margin-top: 6px;
  }

  /* Cài đặt. */
  .settings h3,
  .server h3,
  section h3 {
    margin: 0 0 12px;
    font-size: var(--fs-md);
  }
  .per-kind summary {
    cursor: pointer;
    min-height: 32px;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--muted);
  }
  .per-kind > p {
    margin: 6px 0 10px;
  }
  .kinds {
    display: grid;
    gap: 10px;
  }
  .field.kind {
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr);
    align-items: center;
    gap: 10px;
  }
  /* Hàng hai của mỗi loại việc: ô chọn model, thẳng cột với ô mức suy luận. */
  .field.kind select + select {
    grid-column: 2;
  }
  .field.kind label {
    font-weight: 500;
  }
  .field.kind select {
    min-height: 44px;
  }
  .save {
    width: 100%;
  }
  @media (min-width: 768px) {
    .save {
      width: auto;
      min-width: 160px;
    }
    .save-row {
      justify-content: flex-end;
    }
  }
  .settings .notice {
    margin: 0;
  }
</style>

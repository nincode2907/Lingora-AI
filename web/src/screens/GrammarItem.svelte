<script>
  /**
   * Một mẫu ngữ pháp (Grammar Studio). Hai chế độ:
   *   Học: bài giảng có cấu trúc (khối cố định; chưa có thì giải thích chữ cũ), bài tập làm thử (chấm
   *        ngay, ghi lượt làm thử, KHÔNG vào lịch ôn), các mẫu liên quan.
   *   Soạn sửa: sửa giải thích và nhóm chức năng, thêm/gỡ liên kết, soạn lại; hiện nguồn (AI hay sếp).
   * «Bắt đầu học» chỉ xếp việc soạn bài (không tạo thẻ); «Thêm vào lịch ôn» là việc riêng.
   * «Cần biết trước» (sếp thêm hoặc xác nhận) chặn lộ trình; «Nên học trước» (AI đề xuất) chỉ nhắc.
   */
  import { backTo } from '../back-nav.js';
  import { patternName } from '../grammar-view.js';
  import { onMount, tick } from 'svelte';
  import { trace } from '../lesson-trace.js';
  import { flashFresh, onAiDone } from '../ai-watch.js';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import { href } from '../router.js';
  import EditableField from '../components/EditableField.svelte';
  import ExerciseBody from '../components/ExerciseBody.svelte';
  import LessonBlock from '../components/LessonBlock.svelte';
  import OriginBadge from '../components/OriginBadge.svelte';
  import Segmented from '../components/Segmented.svelte';
  import SourceDocs from '../components/SourceDocs.svelte';
  import { lastProblem } from '../coach.js';
  import { activeExercise, answerKeyAction, nextExercise } from '../answer-keys.js';
  import { defaultLessonTab } from '../lesson-view.js';

  let { id } = $props();

  // Mở lại mẫu đã xem thì hiện ngay bản lần trước, rồi tải bản mới.
  // svelte-ignore state_referenced_locally
  const cached = peek(`/grammar/${id}`);
  const fromCache = !!cached;

  let data = $state(cached ?? null);
  let error = $state('');
  let notice = $state('');
  // Bài giảng mới vừa xong trong lúc sếp đang ở tab «Soạn sửa» (tab này không vẽ bài giảng).
  let freshReady = $state(false);
  let busy = $state(false);
  let all = $state(peek('/grammar')?.items ?? []);
  let groupList = $state(peek('/grammar')?.groups ?? []);
  let mode = $state('learn');
  let lessonTab = $state(null);
  let linkKind = $state('prerequisite');
  let linkTarget = $state('');
  // Kết quả làm thử theo id bài: { correct, expected, given, type, feedbackVi }.
  let tried = $state({});
  let radarConfirmed = $state(false);
  let radarReopened = $state(false);
  // Lúc bài hiện lên (đo thời gian trả lời), theo id bài; không cần phản ứng nên là object thường.
  const shown = {};
  // Số lần «Thử lại» theo bài: đổi khoá để dựng lại bài từ đầu (xoá phần đã chọn dở).
  let attempts = $state({});

  // Phím tắt chỉ tác động một bài trên trang: bài đang có tiêu điểm hoặc vừa làm, chưa có thì bài đầu
  // tiên chưa làm. Phím 1–9 chọn phương án; đã chấm thì Enter / Space sang bài kế tiếp chưa làm.
  let activeId = $state(null);
  const practiced = $derived(
    mode === 'learn' ? [...(data?.exercises ?? []), ...(data?.confusables ?? []).flatMap((c) => c.exercises)] : [],
  );
  const active = $derived(activeExercise(practiced, activeId, tried));
  const nextOf = (ex) => nextExercise(practiced, ex.id, tried);
  const isChoice = (ex) => ex.type === 'choice' || ex.type === 'situation';

  function onKey(e) {
    const ex = active;
    if (!ex) return;
    const opts = isChoice(ex) ? (ex.options ?? []) : [];
    const act = answerKeyAction(e, {
      count: opts.length,
      answered: !!tried[ex.id],
      busy,
      blocked: !!document.getElementById('more-sheet'),
    });
    if (!act) return;
    if (act.type === 'choose') {
      e.preventDefault();
      tryExercise(ex, { choice: opts[act.index] });
    } else if (act.type === 'next') {
      const next = nextOf(ex);
      if (!next) return;
      e.preventDefault();
      activeId = next.id;
      document.getElementById(`ex-${next.id}`)?.scrollIntoView({ block: 'center', behavior: 'smooth' });
    }
  }

  // Mẫu như «〜に（destination）»: chú thích tiếng Anh trong ngoặc tách ra dòng nhỏ, tiêu đề chỉ giữ mẫu chính.
  function splitPattern(p) {
    const m = String(p ?? '').match(/^(.*?)\s*[（(]([^（()）]+)[）)]\s*$/);
    return m && m[1] ? { main: m[1], note: m[2] } : { main: p ?? '', note: '' };
  }

  const pat = $derived(splitPattern(data?.pattern));

  // Đầu mẫu đã cuộn khuất (dưới thanh trên của app): thanh dính hiện tên mẫu.
  let heroEl = $state(null);
  let heroHidden = $state(false);
  $effect(() => {
    if (!heroEl || typeof IntersectionObserver !== 'function') return;
    const top = parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--topbar-h')) || 0;
    const io = new IntersectionObserver(([e]) => (heroHidden = !e.isIntersecting), {
      rootMargin: `-${top + 56}px 0px 0px 0px`,
    });
    io.observe(heroEl);
    return () => io.disconnect();
  });
  const tab = $derived(lessonTab ?? defaultLessonTab(data));
  const shownLesson = $derived(tab === 'alt' ? data?.lesson_alt : data?.lesson);
  const editing = $derived(mode === 'edit');

  const MODE_OPTIONS = [
    { value: 'learn', label: 'Học' },
    { value: 'edit', label: 'Soạn sửa' },
  ];
  const KIND_OPTIONS = [
    { value: 'prerequisite', label: 'Cần biết trước' },
    { value: 'recommended_before', label: 'Nên học trước' },
    { value: 'confusable', label: 'Dễ nhầm' },
    { value: 'related', label: 'Liên quan' },
    { value: 'extension', label: 'Mở rộng' },
  ];
  const STATUS_LABEL = {
    none: 'chưa học',
    learning: 'đang học',
    solid: 'đã vững',
  };
  const JOB_LABEL = {
    pending: 'đang chờ soạn',
    running: 'đang soạn',
    done: 'đã soạn',
    failed: 'soạn chưa được',
  };
  const JOB_WHAT = ['phần giải thích', 'bài tập', 'bài giảng', 'cách giảng khác'];
  const JOB_TITLE = ['Giải thích', 'Bài tập', 'Bài giảng', 'Cách giảng khác'];

  const jobs = $derived([data?.enrich_job, data?.exercises_job, data?.lesson_job, data?.lesson_alt_job]);
  const started = $derived(
    !!(data?.lesson || data?.exercises?.length || jobs.some((j) => j && j.status !== 'failed')),
  );

  // Còn việc AI đang chờ hoặc đang chạy (và Lingora Coach đã kết nối) thì tải lại định kỳ.
  const POLL_MS = 5000;
  let timer = null;
  let closed = false;

  function waiting() {
    const list = [data?.enrich_job, data?.exercises_job, data?.lesson_job, data?.lesson_alt_job];
    return data?.ai_enabled && list.some((j) => j && (j.status === 'pending' || j.status === 'running'));
  }

  function poll() {
    clearTimeout(timer);
    if (waiting() && !closed) timer = setTimeout(load, POLL_MS);
  }

  // Thứ tự yêu cầu: trả lời đến sau một yêu cầu mới hơn thì bỏ, không ghi đè dữ liệu mới (lượt hỏi định
  // kỳ và lượt tải khi nhận tin “AI xong” có thể chạy chồng nhau).
  let reqSeq = 0;
  let appliedSeq = 0;
  const lessonRev = (d) => d?.lesson?.revision ?? null;

  async function load(retried = false, reason = 'poll') {
    const wasBusy = waiting();
    const hadLesson = !!data?.lesson;
    const oldRev = lessonRev(data);
    const seq = ++reqSeq;
    const watch = wasBusy || reason !== 'poll';
    if (watch) trace('request', { item: Number(id), seq, reason });
    let fresh;
    try {
      fresh = await api.grammarPage(id);
    } catch (e) {
      error = e.message;
      poll();
      return;
    }
    if (seq < appliedSeq) {
      trace('response', { item: Number(id), seq, stale: true, revision: lessonRev(fresh) });
      return;
    }
    appliedSeq = seq;
    data = fresh;
    ensureTimers();
    const newRev = lessonRev(data);
    const changed = !!newRev && newRev !== oldRev;
    if (watch || changed) {
      trace('response', {
        item: Number(id),
        seq,
        revision: newRev,
        job: data.lesson_job?.status ?? null,
      });
    }
    if (changed && oldRev !== null) {
      // Soạn lại xong: thay câu “Đã xếp việc soạn lại” bằng câu báo đã xong.
      notice = editing ? '' : 'Bài giảng mới đã soạn xong.';
      freshReady = editing;
    }
    if (watch || changed) {
      await tick();
      const shownRev = document.querySelector('[data-lesson-revision]')?.getAttribute('data-lesson-revision') || null;
      trace('render', { item: Number(id), revision: shownRev, mode, tab });
    }
    // Việc soạn vừa xong: nháy phần bài giảng; báo xong mà chưa thấy bài (đọc trước lúc ghi) thì đọc lại một lần.
    if (wasBusy && !waiting() && data) {
      if (!data.lesson && data.lesson_job?.status === 'done' && !retried) {
        setTimeout(() => !closed && load(true, 'retry'), 1500);
        return;
      }
      if ((data.lesson && !hadLesson) || changed) flashFresh();
    }
    poll();
  }

  async function act(fn, done) {
    busy = true;
    error = '';
    notice = '';
    try {
      const out = await fn();
      notice = done(out);
      await load();
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  const schedule = () =>
    act(
      () => api.scheduleGrammar(id),
      (o) =>
        (o.created ? 'Đã thêm mẫu vào lịch ôn.' : 'Mẫu đã có trong lịch ôn (giữ nguyên lịch).') +
        (o.missing_prerequisites?.length
          ? ` Lưu ý: mẫu cần biết trước chưa vững: ${o.missing_prerequisites.join(', ')}.`
          : ''),
    );
  async function learn() {
    busy = true;
    error = '';
    notice = '';
    try {
      data = await api.learnGrammar(id);
      ensureTimers();
      notice = waiting()
        ? `${brand.features.coach} đang soạn bài giảng và bài tập; trang tự cập nhật khi xong. Chưa tạo thẻ ôn.`
        : 'Bài đã sẵn sàng. Làm thử ở đây không tính vào lịch ôn.';
      poll();
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }
  const regenerate = () =>
    act(
      () => api.regenerateGrammar(id),
      () => `Đã xếp việc soạn lại; bản sếp đã sửa tay được giữ nguyên.`,
    );
  const retry = (jobId) => act(() => api.retryJob(jobId), () => 'Đã đặt lại việc để chạy lại.');

  // Liên kết: máy chủ trả lại cả trang sau khi thêm hoặc gỡ.
  async function link(kind, targetId) {
    busy = true;
    error = '';
    notice = '';
    try {
      data = await api.addLink(id, kind, Number(targetId));
      linkTarget = '';
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }
  async function unlink(kind, targetId) {
    busy = true;
    error = '';
    notice = '';
    try {
      data = await api.removeLink(id, kind, targetId);
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  // Nhóm chức năng: sửa tay là bản sếp, AI không ghi đè.
  async function toggleGroup(gid) {
    const cur = (data?.groups ?? []).map((g) => g.id);
    const next = cur.includes(gid) ? cur.filter((g) => g !== gid) : [...cur, gid];
    await act(() => api.editField(id, 'groups', next), () => 'Đã lưu nhóm (bản sếp sửa, AI không ghi đè).');
  }

  // Mốc giờ hiện bài (lần đầu thấy hoặc sau «Thử lại»).
  function startTimer(ex) {
    shown[ex.id] = { perf: performance.now() };
  }
  function ensureTimers() {
    for (const ex of [...(data?.exercises ?? []), ...(data?.confusables ?? []).flatMap((c) => c.exercises)]) {
      if (!shown[ex.id]) startTimer(ex);
    }
  }

  // Làm thử: máy chủ chấm bằng đáp án đã lưu, ghi lượt làm thử; không đụng thẻ ôn, không gọi AI.
  async function tryExercise(ex, response) {
    activeId = ex.id;
    busy = true;
    error = '';
    try {
      const start = shown[ex.id] ?? { perf: performance.now() };
      const out = await api.practiceGrammar(id, {
        ...response,
        exercise_id: ex.id,
        response_ms: Math.min(86_400_000, Math.max(0, Math.round(performance.now() - start.perf))),
      });
      tried = {
        ...tried,
        [ex.id]: {
          correct: Boolean(out.correct),
          expected: out.expected ?? '',
          given: out.given ?? response.choice ?? response.typed ?? '',
          type: ex.type,
          feedbackVi: out.feedback_vi ?? '',
          errorReasonVi: out.error_reason_vi ?? '',
          offTarget: Boolean(out.off_target),
        },
      };
      if (data) data = { ...data, practice: out.practice ?? data.practice };
      if (out.radar_confirmed) radarConfirmed = true;
      if (out.radar_reopened) radarReopened = true;
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  const again = (ex) => {
    const { [ex.id]: _dropped, ...rest } = tried;
    tried = rest;
    activeId = ex.id;
    startTimer(ex);
    attempts = { ...attempts, [ex.id]: (attempts[ex.id] ?? 0) + 1 };
  };

  const linkedOf = (kind) =>
    ({
      prerequisite: data?.prerequisites,
      recommended_before: data?.recommended,
      confusable: data?.confusables,
      related: data?.related,
      extension: data?.extension,
    })[kind] ?? [];
  const otherPatterns = $derived(
    all.filter((g) => g.id !== Number(id) && !linkedOf(linkKind).some((p) => p.id === g.id)),
  );

  // Bài giảng, giải thích, bài tập vừa soạn xong ở nền: tải lại ngay (không chờ lượt hỏi kế), nháy phần đổi.
  onMount(() =>
    onAiDone(async (d) => {
      if (!(d.kinds ?? []).some((k) => k.startsWith('grammar_'))) return;
      // Sếp đang làm bài trên trang có sẵn bài giảng: không dựng lại giữa chừng; mở lại trang sẽ thấy bản mới.
      if (data?.lesson && Object.keys(tried).length > 0) return;
      const before = JSON.stringify([data?.lesson, data?.explanation_vi, data?.exercises?.length]);
      trace('event', { item: Number(id), kinds: d.kinds ?? [] });
      await load(false, 'ai-done');
      if (JSON.stringify([data?.lesson, data?.explanation_vi, data?.exercises?.length]) !== before) flashFresh();
    }),
  );

  onMount(() => {
    load();
    api
      .grammar(null)
      .then((r) => {
        all = r.items;
        groupList = r.groups ?? [];
      })
      .catch(() => {});
    return () => {
      closed = true;
      clearTimeout(timer);
    };
  });
</script>

<svelte:window onkeydown={onKey} />

{#snippet practice(ex)}
  <!-- Tiêu điểm (Tab, bấm) vào bài nào thì phím tắt và gợi ý phím theo bài đó. -->
  <div class="exercise" id="ex-{ex.id}" onfocusin={() => (activeId = ex.id)}>
    {#key `${ex.id}:${attempts[ex.id] ?? 0}`}
      <ExerciseBody
        data={ex}
        feedback={tried[ex.id] ?? null}
        {busy}
        hotkeys={active?.id === ex.id}
        onanswer={(r) => tryExercise(ex, r)}
      />
    {/key}
    {#if tried[ex.id]}
      {#if tried[ex.id].errorReasonVi}<p class="fb small"><strong>Chỗ sai:</strong> {tried[ex.id].errorReasonVi}</p>{/if}
      {#if tried[ex.id].feedbackVi}<p class="fb small">{tried[ex.id].feedbackVi}</p>{/if}
      <button class="btn link" onclick={() => again(ex)}>Thử lại</button>
      {#if active?.id === ex.id && nextOf(ex)}
        <span class="next-key muted small"><kbd>Enter</kbd> bài tiếp</span>
      {/if}
    {/if}
  </div>
{/snippet}

{#snippet linkList(list, kind, aiLabel, withStatus)}
  <ul class="links">
    {#each list as p (p.id)}
      <li>
        <a class="plink" href={href('grammar', String(p.id))}>
          <span class="ja pat">{patternName(p.pattern, p.label_vi)}</span>
          {#if p.level}<span class="badge">N{p.level}</span>{/if}
          {#if withStatus && p.status}
            <span class="badge" class:ok={p.status === 'solid'} class:warn={p.status === 'learning'}>{STATUS_LABEL[p.status]}</span>
          {/if}
        </a>
        {#if editing}
          <OriginBadge origin={p.origin} {aiLabel} />
          <button class="btn link sm unlink" disabled={busy} onclick={() => unlink(kind, p.id)}>Gỡ</button>
        {/if}
      </li>
    {/each}
  </ul>
{/snippet}

<div class="gi">
  <!-- Thanh trên dính khi cuộn: nút quay về luôn trong tầm tay; cuộn qua đầu mẫu thì hiện tên mẫu. -->
  <div class="bar" class:stuck={heroHidden}>
    <a class="back" href="#/grammar" onclick={(e) => backTo('#/grammar', e)}>
      <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m15 6-6 6 6 6" /></svg>
      Ngữ pháp
    </a>
    {#if data}
      <span class="bar-title" aria-hidden={!heroHidden}>
        <span class="ja">{pat.main}</span>
        {#if data.label_vi?.value ?? pat.note}<span class="bar-note">{data.label_vi?.value ?? pat.note}</span>{/if}
        {#if data.level}<span class="badge ok">N{data.level}</span>{/if}
      </span>
    {/if}
  </div>

  {#if error}<p class="error">{error}</p>{/if}

  {#if !data && !error}
    <!-- Khung chờ: đầu mẫu + hai khối nội dung. -->
    <div aria-hidden="true">
      <div class="skeleton sk-hero"></div>
      <div class="skeleton sk-block" style="margin-top: 20px"></div>
      <div class="skeleton sk-block" style="margin-top: 16px"></div>
    </div>
  {:else if data}
    <header class="hero card raised" class:reveal={!fromCache} bind:this={heroEl}>
      <div class="badges">
        <span class="eyebrow">Mẫu ngữ pháp</span>
        {#if data.level}<span class="badge ok">N{data.level}</span>{/if}
        {#each data.groups ?? [] as g (g.id)}<span class="badge group">{g.label}</span>{/each}
      </div>
      <h1 class="ja">{pat.main}</h1>
      {#if pat.note}
        <p class="qual">
          {data.label_vi?.value ?? pat.note}
          {#if !data.label_vi}<span class="en" title="Tiếng Anh, chưa dịch">EN</span>{:else if editing}<OriginBadge origin={data.label_vi.origin} />{/if}
        </p>
      {/if}
      <p class="gloss">
        {#if data.meanings_vi?.value?.length}
          {data.meanings_vi.value.join('; ')}
          {#if editing}<OriginBadge origin={data.meanings_vi.origin} />{/if}
        {:else if data.gloss_vi?.value}
          {data.gloss_vi.value}
          {#if editing}<OriginBadge origin={data.gloss_vi.origin} />{/if}
        {:else if data.meaning_en}
          {data.meaning_en} <span class="muted small">(tiếng Anh, tạm)</span>
        {/if}
      </p>
      <div class="hero-actions">
        {#if !started}
          <button class="btn primary" disabled={busy} onclick={learn}>Bắt đầu học</button>
        {/if}
        {#if data.card}
          <span class="in-review">
            <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m5 12 5 5 9-10" /></svg>
            Đã trong lịch ôn
          </span>
        {:else}
          <button class="btn" class:primary={started} disabled={busy} onclick={schedule}>Thêm vào lịch ôn</button>
        {/if}
        {#if editing}
          <button class="btn" disabled={busy} onclick={regenerate}>Soạn lại</button>
        {/if}
      </div>
      {#if notice}<p class="msg" role="status">{notice}</p>{/if}
      {#if freshReady && editing}
        <p class="msg" role="status">
          Bài giảng mới đã soạn xong.
          <button class="btn link sm" type="button" onclick={() => ((mode = 'learn'), (freshReady = false))}>Xem ở tab Học</button>
        </p>
      {/if}
    </header>

    <div class="mode">
      <Segmented options={MODE_OPTIONS} value={mode} onchange={(v) => (mode = v)} label="Chế độ trang" minItem={110} />
    </div>

    <div class="notes">
      {#if !data.ai_enabled}
        <p class="status">
          <i class="dot" aria-hidden="true"></i>
          <span>
            {brand.features.coach} chưa kết nối: bài giảng và bài tập do Coach soạn sẽ hiện khi kết nối. Sếp tự viết giải
            thích thì dùng được ngay; thêm vào lịch ôn vẫn ôn được bằng thẻ lật. <a href="#/ai-admin">Kiểm tra kết nối</a>
          </span>
        </p>
      {/if}
      {#each jobs as j, i (i)}
        {#if j?.status === 'failed'}
          <p class="error small">
            {brand.features.coach} chưa soạn được {JOB_WHAT[i]}{lastProblem(j) ? ` (${lastProblem(j)})` : ''}.
            <button class="btn link" disabled={busy} onclick={() => retry(j.id)}>Thử lại</button>
          </p>
        {:else if j && (j.status === 'pending' || j.status === 'running')}
          <p class="status"><i class="dot busy" aria-hidden="true"></i><span>{JOB_TITLE[i]}: {JOB_LABEL[j.status]}…</span></p>
        {/if}
      {/each}
      {#each data.doc_jobs ?? [] as j (j.id)}
        {#if j.status === 'failed'}
          <p class="error small">
            {brand.features.coach} chưa soạn được phần theo tài liệu{lastProblem(j) ? ` (${lastProblem(j)})` : ''}.
            <button class="btn link" disabled={busy} onclick={() => retry(j.id)}>Thử lại</button>
          </p>
        {:else if j.status === 'pending' || j.status === 'running'}
          <p class="status"><i class="dot busy" aria-hidden="true"></i><span>Soạn nghĩa và ví dụ theo tài liệu: {JOB_LABEL[j.status]}…</span></p>
        {/if}
      {/each}
      <SourceDocs documents={data.source_documents ?? []} />
    </div>

    <!-- Hẹp: một cột theo thứ tự `order`; rộng (khung ≥ 900px): cột chính + cột phụ. -->
    <div class="cols">
      <div class="main">
        <section class="card sec" style="order: 1" class:reveal={!fromCache} data-ai-fresh>
          <div class="sec-head">
            <h2>Bài giảng</h2>
            {#if data.lesson && data.lesson_alt}
              <Segmented
                options={[
                  { value: 'alt', label: 'Cách giảng khác' },
                  { value: 'main', label: 'Bài đầu' },
                ]}
                value={tab}
                onchange={(v) => (lessonTab = v)}
                label="Bài giảng"
                minItem={120}
              />
            {/if}
          </div>
          {#if shownLesson && !editing}
            {#if tab === 'alt'}
              <p class="hint">{brand.features.coach} đổi cách giảng vì sếp còn sai lặp lại cùng một kiểu với cách trước.</p>
            {/if}
            <div data-lesson-revision={shownLesson.revision ?? ''}>
              <LessonBlock lesson={shownLesson} selfId={data.id} alt={tab === 'alt'} />
            </div>
          {:else if editing}
            {#if data.lesson}
              <p class="hint">
                Bài giảng có cấu trúc do {brand.features.coach} soạn <OriginBadge origin={data.lesson.origin} />. Giải thích chữ
                dưới đây là bản dự phòng (hiện khi chưa có bài giảng), sửa tay được.
              </p>
            {/if}
            <EditableField
              itemId={data.id}
              field="explanation_vi"
              multiline
              value={data.explanation_vi?.value ?? ''}
              origin={data.explanation_vi?.origin ?? ''}
              aiLabel="AI soạn"
              placeholder="Chưa có giải thích (AI soạn ở nền, hoặc tự viết)"
              onsaved={() => load()}
            />
          {:else if data.explanation_vi?.value}
            <p class="plain">{data.explanation_vi.value}</p>
          {:else}
            <p class="hint">
              {started
                ? `${brand.features.coach} đang soạn bài giảng cho mẫu này.`
                : 'Chưa có bài giảng. Bấm “Bắt đầu học” để Coach soạn bài giảng và bài tập.'}
            </p>
          {/if}
          {#if data.examples?.length}
            <h3 class="sub-h">Câu ví dụ theo tài liệu</h3>
            <div class="examples">
              {#each data.examples as ex (ex.id)}
                <div class="panel gexample">
                  <div class="ja sentence">{ex.text}</div>
                  {#if ex.reading}<div class="ja muted small">{ex.reading}</div>{/if}
                  {#if editing}
                    <EditableField
                      itemId={ex.id}
                      field="translation_vi"
                      value={ex.translation_vi?.value ?? ''}
                      origin={ex.translation_vi?.origin ?? ''}
                    />
                  {:else if ex.translation_vi?.value}
                    <div class="muted">{ex.translation_vi.value}</div>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}
          {#if !data.lesson && data.explanation_alt?.value}
            <div class="panel alt">
              <div class="alt-head">
                <span>Cách giảng khác (soạn vì hay sai cùng một kiểu)</span>
                <OriginBadge origin={data.explanation_alt.origin} />
              </div>
              <p>{data.explanation_alt.value}</p>
            </div>
          {/if}
        </section>

        {#if !editing}
          <section class="card sec" style="order: 2" class:reveal={!fromCache}>
            <div class="sec-head">
              <h2>Làm thử</h2>
              {#if data.practice?.attempts}
                <span class="muted small">Đã làm {data.practice.attempts} lượt, đúng {data.practice.correct}</span>
              {/if}
            </div>
            {#if data.exercises.length}
              <p class="hint">
                Làm thử ở đây không tính vào lịch ôn, nhưng Lingora Coach vẫn ghi nhận sếp làm được gì.{data.card ? '' : ' Thêm vào lịch ôn để được nhắc ôn đúng lúc.'}
              </p>
              {#if radarReopened}
                <p class="hint">Mẫu này Coach từng xác nhận sếp đã biết, nhưng sếp vừa làm sai: mẫu quay lại lịch học để củng cố.</p>
              {/if}
              {#if radarConfirmed}
                <p class="hint ok">Sếp đã đúng mẫu này đủ số lần cách nhau thật, có cả câu thăm dò: Coach ghi nhận sếp đã biết và bỏ phần học mới của nó trên lộ trình.</p>
              {/if}
              {#each data.exercises as ex (ex.id)}
                {@render practice(ex)}
              {/each}
            {:else}
              <p class="hint">
                {started ? `${brand.features.coach} đang soạn bài tập (nhiều dạng khác nhau).` : 'Chưa có bài tập.'}
              </p>
            {/if}
          </section>
        {/if}

        {#if data.errors.length || data.mistakes.length}
          <section class="card flat sec" style="order: 5">
            <h2>Lỗi hay mắc</h2>
            {#if data.errors.length}
              <div class="chips errs">
                {#each data.errors as e (e.category)}
                  <span class="badge bad">{e.label} · {e.count} lần</span>
                {/each}
              </div>
            {/if}
            {#each data.mistakes as m (m.id)}
              <div class="mistake">
                <div><span class="ja">{m.given}</span> → <span class="ja ok-text">{m.expected}</span></div>
                <div class="muted small">
                  {#if m.status === 'analyzed'}
                    {m.category_label}: {m.cause}
                  {:else if m.status === 'pending'}
                    Đang chờ {brand.features.coach} phân tích nguyên nhân…
                  {:else}
                    Đã tính là đúng.
                  {/if}
                </div>
              </div>
            {/each}
          </section>
        {/if}
      </div>

      <div class="side">
        {#if editing}
          <section class="card flat sec" style="order: 2">
            <h2>Nhóm chức năng</h2>
            <p class="hint">
              Một mẫu có thể thuộc nhiều nhóm. {data.groups_origin === 'manual'
                ? 'Đang dùng bản sếp chọn.'
                : data.groups_origin === 'ai'
                  ? `${brand.features.coach} gắn; sếp chọn lại thì AI không ghi đè.`
                  : 'Chưa gắn nhóm.'}
            </p>
            <div class="group-pick">
              {#each groupList as g (g.id)}
                {@const on = (data.groups ?? []).some((x) => x.id === g.id)}
                <button class="gchip" class:on aria-pressed={on} disabled={busy} onclick={() => toggleGroup(g.id)}>{g.label}</button>
              {/each}
            </div>
          </section>
        {/if}

        {#if data.prerequisites.length || editing}
          <section class="card flat sec" style="order: 3">
            <h2>Cần biết trước</h2>
            {#if data.prerequisites_not_solid > 0}
              <p class="warn small">
                {data.prerequisites_not_solid} mẫu dưới đây chưa vững. Vẫn học được mẫu này, nhưng nên ôn các mẫu đó trước.
              </p>
            {/if}
            {#if data.prerequisites.length}
              {@render linkList(data.prerequisites, 'prerequisite', 'AI đề xuất', true)}
            {:else}
              <p class="hint">Chưa có. Chỉ mẫu sếp thêm hoặc xác nhận ở đây mới chặn lộ trình.</p>
            {/if}
          </section>
        {/if}

        {#if data.recommended?.length}
          <section class="card flat sec" style="order: 3">
            <h2>Nên học trước</h2>
            <p class="hint">{brand.features.coach} đề xuất; chỉ để tham khảo, không chặn lộ trình.</p>
            {@render linkList(data.recommended, 'recommended_before', 'AI đề xuất', true)}
          </section>
        {/if}

        <section class="card flat sec" style="order: 4">
          <h2>Dễ nhầm</h2>
          {#if data.confusables.length}
            {#each data.confusables as c (c.id)}
              <div class="confusable">
                <div class="conf-head">
                  <a class="plink" href={href('grammar', String(c.id))}>
                    <span class="ja pat">{patternName(c.pattern, c.label_vi)}</span>
                    {#if c.level}<span class="badge">N{c.level}</span>{/if}
                  </a>
                  {#if c.personal}<span class="badge warn">Sếp từng nhầm</span>{/if}
                  {#if editing}
                    <OriginBadge origin={c.origin} aiLabel="AI nối" />
                    <button class="btn link sm unlink" disabled={busy} onclick={() => unlink('confusable', c.id)}>Gỡ</button>
                  {/if}
                </div>
                {#if c.explanation_vi}
                  <p class="contrast">{c.explanation_vi}</p>
                {:else}
                  <p class="hint">Bài so sánh hai mẫu đang chờ soạn.</p>
                {/if}
                {#if !editing}
                  {#each c.exercises as ex (ex.id)}
                    {@render practice(ex)}
                  {/each}
                {/if}
              </div>
            {/each}
          {:else}
            <p class="hint">
              Chưa có. Khi sếp trả lời nhầm giữa hai mẫu, {brand.features.coach} nối chúng ở đây, soạn bài so sánh và hẹn
              một câu kiểm tra lại vào ngày hôm sau.
            </p>
          {/if}
        </section>

        {#if data.related?.length || data.extension?.length}
          <section class="card flat sec" style="order: 6">
            {#if data.related?.length}
              <h2>Liên quan</h2>
              {@render linkList(data.related, 'related', 'AI gợi ý', false)}
            {/if}
            {#if data.extension?.length}
              <h2 class:gap={data.related?.length}>Mở rộng</h2>
              {@render linkList(data.extension, 'extension', 'AI gợi ý', false)}
            {/if}
          </section>
        {/if}

        {#if editing}
          <section class="card flat sec" style="order: 7">
            <h2>Thêm liên kết</h2>
            <form
              class="addlink"
              onsubmit={(e) => {
                e.preventDefault();
                if (linkTarget) link(linkKind, linkTarget);
              }}
            >
              <label class="field">
                <span class="muted small">Loại liên kết</span>
                <select class="input" bind:value={linkKind}>
                  {#each KIND_OPTIONS as k (k.value)}<option value={k.value}>{k.label}</option>{/each}
                </select>
              </label>
              <select class="input" bind:value={linkTarget} aria-label="Mẫu cần nối">
                <option value="">Chọn mẫu…</option>
                {#each otherPatterns as g (g.id)}
                  <option value={g.id}>{patternName(g.pattern, g.label_vi)}{g.level ? ` (N${g.level})` : ''}</option>
                {/each}
              </select>
              <button class="btn" type="submit" disabled={busy || !linkTarget}>Thêm</button>
            </form>
          </section>
        {/if}
      </div>
    </div>
  {/if}
</div>

<style>
  .gi {
    container-type: inline-size;
  }
  .bar {
    position: sticky;
    top: var(--topbar-h);
    z-index: 6;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    margin: -8px -16px 4px;
    padding: 0 16px;
    transition:
      background-color var(--dur) var(--ease),
      box-shadow var(--dur) var(--ease);
  }
  .bar.stuck {
    background: color-mix(in srgb, var(--bg) 95%, transparent);
    backdrop-filter: saturate(1.4) blur(10px);
    -webkit-backdrop-filter: saturate(1.4) blur(10px);
    box-shadow: 0 1px 0 var(--line);
  }
  .bar-title {
    display: flex;
    align-items: baseline;
    gap: 6px;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    opacity: 0;
    transform: translateY(6px);
    pointer-events: none;
    transition:
      opacity var(--dur) var(--ease),
      transform var(--dur) var(--ease-out);
  }
  .bar.stuck .bar-title {
    opacity: 1;
    transform: none;
  }
  .bar-title .ja {
    font-size: var(--fs-lg);
    font-weight: 700;
  }
  .bar-note {
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--theme-ink);
    font-size: var(--fs-sm);
    font-weight: 600;
  }
  .bar-title .badge {
    flex: none;
  }
  @media (prefers-reduced-motion: reduce) {
    .bar,
    .bar-title {
      transition: none;
    }
  }
  .back {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 2px;
    min-height: 44px;
    margin: 0 0 0 -6px;
    padding: 0 10px 0 4px;
    border-radius: 10px;
    color: var(--muted);
    font-weight: 600;
    text-decoration: none;
    transition: color var(--dur-fast);
  }
  @media (hover: hover) {
    .back:hover {
      color: var(--theme);
    }
  }

  /* Đầu mẫu */
  .hero {
    padding: 20px 20px 22px;
    background: linear-gradient(180deg, var(--theme-soft), var(--card) 70%);
  }
  .badges {
    display: flex;
    align-items: center;
    gap: 8px;
  }
  .badges .eyebrow {
    margin: 0;
  }
  .hero h1 {
    margin: 6px 0 4px;
    font-size: 2.5rem;
    font-weight: 750;
    line-height: 1.2;
    letter-spacing: -0.02em;
    overflow-wrap: anywhere;
  }
  .gloss {
    margin: 0;
    font-size: var(--fs-lg);
    color: var(--text);
  }
  .qual {
    margin: -2px 0 6px;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--theme-ink);
  }
  .qual .en {
    display: inline-block;
    margin-left: 6px;
    padding: 0 4px;
    border: 1px solid var(--line);
    border-radius: 4px;
    font-size: 0.62rem;
    font-weight: 600;
    letter-spacing: 0.04em;
    line-height: 1.4;
    color: var(--muted);
  }
  .hero-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 18px;
  }
  .msg {
    margin: 14px 0 0;
    padding: 10px 14px;
    border-radius: var(--radius-sm);
    background: var(--card);
    color: var(--theme-ink);
    border: 1px solid color-mix(in srgb, var(--theme) 20%, transparent);
  }
  .sk-hero {
    height: 200px;
    border-radius: var(--radius);
  }
  .sk-block {
    height: 160px;
  }

  /* Dòng trạng thái việc AI */
  .notes {
    display: grid;
    gap: 6px;
    margin: 14px 0 0;
  }
  .notes > :global(*) {
    margin: 0;
  }
  .status {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .status .dot {
    flex: none;
    width: 8px;
    height: 8px;
    margin-top: 7px;
    border-radius: 50%;
    background: var(--warn);
  }
  .status .dot.busy {
    background: var(--theme);
    animation: gi-pulse 1.4s ease-in-out infinite;
  }
  @keyframes gi-pulse {
    50% {
      opacity: 0.35;
    }
  }

  /* Bố cục: hẹp một cột (xếp theo order), rộng hai cột */
  .cols {
    display: flex;
    flex-direction: column;
    gap: 16px;
    margin-top: 20px;
  }
  .main,
  .side {
    display: contents;
  }
  @container (min-width: 900px) {
    .cols {
      display: grid;
      grid-template-columns: minmax(0, 1.6fr) minmax(0, 1fr);
      gap: 24px;
      align-items: start;
    }
    .main,
    .side {
      display: grid;
      gap: 16px;
      min-width: 0;
    }
  }

  .sec h2 {
    margin: 0 0 10px;
    font-size: var(--fs-lg);
  }
  .card.flat.sec h2 {
    font-size: var(--fs-md);
  }
  .sub-h {
    margin: 18px 0 8px;
    font-size: var(--fs-sm);
    font-weight: 700;
    color: var(--muted);
  }
  .hint {
    margin: 0 0 10px;
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .examples {
    display: grid;
    gap: 8px;
  }
  .gexample {
    display: grid;
    gap: 4px;
    background: var(--surface-2);
  }
  .sentence {
    font-size: 1.2rem;
    line-height: 1.6;
  }
  .alt {
    margin-top: 14px;
  }
  .alt-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
    margin-bottom: 4px;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--muted);
  }
  .alt p {
    margin: 0;
    white-space: pre-wrap;
  }
  .warn {
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    background: var(--warn-soft);
    color: var(--warn);
  }

  /* Liên kết */
  .links {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .links li,
  .conf-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
  }
  .plink {
    display: inline-flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
    min-height: 44px;
    padding: 0 12px;
    border-radius: 12px;
    background: var(--card);
    border: 1px solid var(--line);
    color: var(--theme-ink);
    text-decoration: none;
    transition:
      border-color var(--dur-fast),
      transform var(--dur-fast) var(--ease);
  }
  .plink:active {
    transform: scale(0.97);
  }
  @media (hover: hover) {
    .plink:hover {
      border-color: var(--theme);
    }
  }
  .pat {
    font-size: 1.1rem;
    font-weight: 650;
  }
  .unlink {
    margin-left: auto;
    color: var(--muted);
  }
  .confusable {
    display: grid;
    gap: 8px;
    padding: 4px 0 12px;
  }
  .confusable:last-of-type {
    padding-bottom: 0;
  }
  .card.flat.sec {
    padding: 16px;
  }
  .confusable + .confusable {
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }
  .contrast {
    margin: 0;
    white-space: pre-wrap;
  }
  .exercise {
    padding: 12px 0 4px;
    border-top: 1px dashed var(--line-strong);
  }
  .sec > .exercise:first-of-type {
    border-top: 0;
  }
  /* Gợi ý phím chỉ hiện trên máy có chuột và bàn phím (cùng quy ước với các màn học). */
  .next-key {
    display: none;
    margin-left: 8px;
  }
  .next-key kbd {
    padding: 0 6px;
    border: 1px solid var(--line-strong);
    border-bottom-width: 2px;
    border-radius: 6px;
    font: inherit;
    font-weight: 600;
  }
  @media (hover: hover) and (pointer: fine) and (min-width: 768px) {
    .next-key {
      display: inline;
    }
  }

  /* Chế độ, nhóm, phần mới của Grammar Studio */
  .mode {
    margin-top: 14px;
    max-width: 320px;
  }
  .badge.group {
    background: var(--surface-2);
    color: var(--muted);
  }
  .in-review {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 44px;
    color: var(--theme-ink);
    font-weight: 600;
  }
  .sec-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 12px;
    margin-bottom: 10px;
  }
  .sec-head h2 {
    margin: 0;
  }
  .plain {
    margin: 0;
    white-space: pre-wrap;
  }
  .fb {
    margin: 8px 0 0;
    color: var(--muted);
  }
  .group-pick {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }
  .gchip {
    min-height: 36px;
    padding: 0 12px;
    border: 1px solid var(--line-strong);
    border-radius: 999px;
    background: var(--card);
    color: var(--text);
    font: inherit;
    font-size: var(--fs-sm);
    cursor: pointer;
  }
  .gchip.on {
    border-color: var(--theme);
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-weight: 600;
  }
  h2.gap {
    margin-top: 16px;
  }
  .field {
    display: grid;
    gap: 4px;
  }

  /* Thêm liên kết */
  .addlink {
    display: grid;
    gap: 10px;
    padding-top: 6px;
  }

  /* Lỗi hay mắc */
  .errs {
    margin-bottom: 10px;
  }
  .mistake {
    padding: 10px 0;
    border-top: 1px solid var(--line);
  }
  .ok-text {
    color: var(--theme-ink);
    font-weight: 600;
  }
</style>

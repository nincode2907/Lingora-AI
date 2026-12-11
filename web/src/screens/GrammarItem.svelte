<script>
  /**
   * Một mẫu ngữ pháp: giải thích tiếng Việt (sửa tay được, bản sửa tay luôn thắng khi AI soạn lại),
   * các mẫu «cần biết trước» (AI đề xuất, bạn thêm hoặc gỡ), các mẫu «dễ nhầm» kèm bài đối chiếu,
   * bài tập làm ngay (mẫu đã trong lịch ôn; chấm không cần AI, lượt làm được ghi như lượt ôn nên có
   * phân tích lỗi và «tính là đúng»), nhóm lỗi hay mắc và các câu sai gần đây.
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import { href } from '../router.js';
  import EditableField from '../components/EditableField.svelte';
  import ExerciseBody from '../components/ExerciseBody.svelte';
  import OriginBadge from '../components/OriginBadge.svelte';
  import OverrideBar from '../components/OverrideBar.svelte';
  import Segmented from '../components/Segmented.svelte';
  import SourceDocs from '../components/SourceDocs.svelte';
  import { lastProblem } from '../coach.js';
  import { activeExercise, answerKeyAction, nextExercise } from '../answer-keys.js';

  let { id } = $props();

  // Mở lại mẫu đã xem thì hiện ngay bản lần trước, rồi tải bản mới.
  // svelte-ignore state_referenced_locally
  const cached = peek(`/grammar/${id}`);
  const fromCache = !!cached;

  let data = $state(cached ?? null);
  let error = $state('');
  let notice = $state('');
  let busy = $state(false);
  let all = $state(peek('/grammar')?.items ?? []);
  let linkKind = $state('prerequisite');
  let linkTarget = $state('');
  // Kết quả làm bài theo id bài: { correct, expected, given, type, logId, overridden, saved, overrideError }.
  let tried = $state({});
  // Id lượt trả lời mới nhất của thẻ ở trang này: chỉ lượt đó còn sửa được bằng «Tính là đúng».
  let latestLogId = $state(null);
  // Lúc bài hiện lên (đo thời gian trả lời), theo id bài; không cần phản ứng nên là object thường.
  const shown = {};
  // Số lần «Thử lại» theo bài: đổi khoá để dựng lại bài từ đầu (xoá phần đã chọn dở).
  let attempts = $state({});

  // Phím tắt chỉ tác động một bài trên trang: bài đang có tiêu điểm hoặc vừa làm (chuột hoặc phím),
  // chưa có thì bài đầu tiên chưa làm. Phím 1–9 chọn phương án của bài chọn đáp án; đã chấm thì Enter / Space sang bài kế
  // tiếp chưa làm.
  let activeId = $state(null);
  const practiced = $derived(
    data?.card ? [...(data.exercises ?? []), ...(data.confusables ?? []).flatMap((c) => c.exercises)] : [],
  );
  const active = $derived(activeExercise(practiced, activeId, tried));
  const nextOf = (ex) => nextExercise(practiced, ex.id, tried);

  function onKey(e) {
    const ex = active;
    if (!ex) return;
    const opts = ex.type === 'choice' ? (ex.options ?? []) : [];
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

  const KIND_OPTIONS = [
    { value: 'prerequisite', label: 'Cần biết trước' },
    { value: 'confusable', label: 'Dễ nhầm' },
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

  // Còn việc AI đang chờ hoặc đang chạy (và Lingora Coach đã kết nối) thì tải lại định kỳ.
  const POLL_MS = 5000;
  let timer = null;
  let closed = false;

  function waiting() {
    const jobs = [data?.enrich_job, data?.exercises_job];
    return data?.ai_enabled && jobs.some((j) => j && (j.status === 'pending' || j.status === 'running'));
  }

  async function load() {
    try {
      data = await api.grammarPage(id);
      ensureTimers();
    } catch (e) {
      error = e.message;
    }
    clearTimeout(timer);
    if (waiting() && !closed) timer = setTimeout(load, POLL_MS);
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

  // Mốc giờ hiện bài (lần đầu thấy hoặc sau «Thử lại»).
  function startTimer(ex) {
    shown[ex.id] = { at: new Date().toISOString(), perf: performance.now() };
  }
  function ensureTimers() {
    for (const ex of [...(data?.exercises ?? []), ...(data?.confusables ?? []).flatMap((c) => c.exercises)]) {
      if (!shown[ex.id]) startTimer(ex);
    }
  }

  // Làm bài ở trang mẫu đi cùng luồng với lượt ôn: máy chủ chấm, ghi lượt trả lời, ghi câu sai và
  // xếp việc phân tích lỗi (AI chạy ở nền).
  async function tryExercise(ex, response) {
    if (!data?.card) return;
    activeId = ex.id;
    busy = true;
    error = '';
    try {
      const start = shown[ex.id] ?? { at: new Date().toISOString(), perf: performance.now() };
      const out = await api.answer(data.card.card_id, {
        ...response,
        exercise_type: ex.type,
        exercise_id: ex.id,
        response_ms: Math.min(86_400_000, Math.max(0, Math.round(performance.now() - start.perf))),
        shown_at: start.at,
      });
      if (out.log_id != null) latestLogId = out.log_id;
      tried = {
        ...tried,
        [ex.id]: {
          correct: Boolean(out.correct),
          expected: out.expected ?? '',
          given: response.choice ?? response.typed ?? '',
          type: ex.type,
          logId: out.log_id ?? null,
          overridden: false,
          saved: false,
          overrideError: '',
        },
      };
      await load();
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  // «Tính là đúng» cho câu bị chấm sai oan (xem OverrideBar).
  async function countCorrect(ex, saveAnswer) {
    const fb = tried[ex.id];
    if (!fb || fb.correct || fb.overridden || fb.logId == null || fb.logId !== latestLogId) return;
    busy = true;
    try {
      const out = await api.overrideLog(fb.logId, { save_answer: Boolean(saveAnswer) });
      tried = {
        ...tried,
        [ex.id]: { ...fb, correct: true, overridden: true, saved: Boolean(out?.saved_answer), overrideError: '' },
      };
      await load();
    } catch (e) {
      tried = { ...tried, [ex.id]: { ...fb, overrideError: e.message } };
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

  const otherPatterns = $derived(
    all.filter(
      (g) =>
        g.id !== Number(id) &&
        !(data?.prerequisites ?? []).some((p) => p.id === g.id && linkKind === 'prerequisite') &&
        !(data?.confusables ?? []).some((p) => p.id === g.id && linkKind === 'confusable'),
    ),
  );

  onMount(() => {
    load();
    api
      .grammar(null)
      .then((r) => (all = r.items))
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
      <OverrideBar
        fb={tried[ex.id]}
        {busy}
        canSave={ex.type === 'cloze' || ex.type === 'ordering'}
        latest={tried[ex.id].logId === latestLogId}
        oncount={(save) => countCorrect(ex, save)}
      />
      <button class="btn link" onclick={() => again(ex)}>Thử lại</button>
      {#if active?.id === ex.id && nextOf(ex)}
        <span class="next-key muted small"><kbd>Enter</kbd> bài tiếp</span>
      {/if}
    {/if}
  </div>
{/snippet}



<div class="gi">
  <a class="back" href="#/grammar">
    <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m15 6-6 6 6 6" /></svg>
    Ngữ pháp
  </a>

  {#if error}<p class="error">{error}</p>{/if}

  {#if !data && !error}
    <!-- Khung chờ: đầu mẫu + hai khối nội dung. -->
    <div aria-hidden="true">
      <div class="skeleton sk-hero"></div>
      <div class="skeleton sk-block" style="margin-top: 20px"></div>
      <div class="skeleton sk-block" style="margin-top: 16px"></div>
    </div>
  {:else if data}
    <header class="hero card raised" class:reveal={!fromCache}>
      <div class="badges">
        <span class="eyebrow">Mẫu ngữ pháp</span>
        {#if data.level}<span class="badge ok">N{data.level}</span>{/if}
      </div>
      <h1 class="ja">{pat.main}</h1>
      {#if pat.note}
        <p class="qual">
          {data.label_vi?.value ?? pat.note}
          {#if data.label_vi}<OriginBadge origin={data.label_vi.origin} />{:else}<span class="en" title="Tiếng Anh, chưa dịch">EN</span>{/if}
        </p>
      {/if}
      <p class="gloss">
        {#if data.meanings_vi?.value?.length}
          {data.meanings_vi.value.join('; ')} <OriginBadge origin={data.meanings_vi.origin} />
        {:else if data.gloss_vi?.value}
          {data.gloss_vi.value} <OriginBadge origin={data.gloss_vi.origin} />
        {:else if data.meaning_en}
          {data.meaning_en} <span class="muted small">(tiếng Anh, tạm)</span>
        {/if}
      </p>
      <div class="hero-actions">
        {#if data.card}
          <button class="btn soft" disabled={busy} onclick={schedule}>
            <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m5 12 5 5 9-10" /></svg>
            Đã trong lịch ôn
          </button>
        {:else}
          <button class="btn primary" disabled={busy} onclick={schedule}>Thêm vào lịch ôn</button>
        {/if}
        <button class="btn" disabled={busy} onclick={regenerate}>Soạn lại</button>
      </div>
      {#if notice}<p class="msg" role="status">{notice}</p>{/if}
    </header>

    <div class="notes">
      {#if !data.ai_enabled}
        <p class="status">
          <i class="dot" aria-hidden="true"></i>
          <span>
            {brand.features.coach} chưa kết nối: giải thích và bài tập do Coach soạn sẽ hiện khi kết nối. Sếp tự viết giải
            thích thì dùng được ngay; thêm vào lịch ôn vẫn ôn được bằng thẻ lật. <a href="#/ai">Kiểm tra kết nối</a>
          </span>
        </p>
      {/if}
      {#each [data.enrich_job, data.exercises_job] as j, i (i)}
        {#if j?.status === 'failed'}
          <p class="error small">
            {brand.features.coach} chưa soạn được {i === 0 ? 'phần giải thích' : 'bài tập'}{lastProblem(j) ? ` (${lastProblem(j)})` : ''}.
            <button class="btn link" disabled={busy} onclick={() => retry(j.id)}>Thử lại</button>
          </p>
        {:else if j && (j.status === 'pending' || j.status === 'running')}
          <p class="status"><i class="dot busy" aria-hidden="true"></i><span>{i === 0 ? 'Giải thích' : 'Bài tập'}: {JOB_LABEL[j.status]}…</span></p>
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
        <section class="card sec" style="order: 1" class:reveal={!fromCache}>
          <h2>Giải thích</h2>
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
          {#if data.examples?.length}
            <h3 class="sub-h">Câu ví dụ</h3>
            <div class="examples">
              {#each data.examples as ex (ex.id)}
                <div class="panel gexample">
                  <div class="ja sentence">{ex.text}</div>
                  {#if ex.reading}<div class="ja muted small">{ex.reading}</div>{/if}
                  <EditableField
                    itemId={ex.id}
                    field="translation_vi"
                    value={ex.translation_vi?.value ?? ''}
                    origin={ex.translation_vi?.origin ?? ''}
                  />
                </div>
              {/each}
            </div>
          {/if}
          {#if data.explanation_alt?.value}
            <div class="panel alt">
              <div class="alt-head">
                <span>Cách giảng khác (soạn vì hay sai cùng một kiểu)</span>
                <OriginBadge origin={data.explanation_alt.origin} />
              </div>
              <p>{data.explanation_alt.value}</p>
            </div>
          {/if}
        </section>

        <section class="card sec" style="order: 2" class:reveal={!fromCache}>
          <h2>Bài tập</h2>
          {#if data.exercises.length}
            {#if data.card}
              <p class="hint">
                Làm ở đây được ghi như một lượt ôn: tính vào lịch ôn, lỗi sai được phân tích và ghi vào “Lỗi hay mắc”.
              </p>
              {#each data.exercises as ex (ex.id)}
                {@render practice(ex)}
              {/each}
            {:else}
              <p class="hint">
                Có {data.exercises.length} bài. Bấm “Thêm vào lịch ôn” để làm bài tại đây: lượt làm được ghi lại để tính
                lịch ôn, tìm lỗi hay mắc và sửa khi bị chấm sai oan.
              </p>
            {/if}
          {:else}
            <p class="hint">Chưa có bài tập (AI soạn ở nền, ít nhất ba dạng khác nhau).</p>
          {/if}
        </section>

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
        <section class="card flat sec" style="order: 3">
          <h2>Cần biết trước</h2>
          {#if data.prerequisites_not_solid > 0}
            <p class="warn small">
              {data.prerequisites_not_solid} mẫu dưới đây chưa vững. Vẫn học được mẫu này, nhưng nên ôn các mẫu đó trước.
            </p>
          {/if}
          {#if data.prerequisites.length}
            <ul class="links">
              {#each data.prerequisites as p (p.id)}
                <li>
                  <a class="plink" href={href('grammar', String(p.id))}>
                    <span class="ja pat">{p.pattern}</span>
                    {#if p.level}<span class="badge">N{p.level}</span>{/if}
                    <span class="badge" class:ok={p.status === 'solid'} class:warn={p.status === 'learning'}>{STATUS_LABEL[p.status]}</span>
                  </a>
                  <OriginBadge origin={p.origin} aiLabel="AI đề xuất" />
                  <button class="btn link sm unlink" disabled={busy} onclick={() => unlink('prerequisite', p.id)}>Gỡ</button>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="hint">Chưa có mẫu nào (AI đề xuất khi soạn xong, hoặc tự thêm).</p>
          {/if}
        </section>

        <section class="card flat sec" style="order: 4">
          <h2>Dễ nhầm</h2>
          {#if data.confusables.length}
            {#each data.confusables as c (c.id)}
              <div class="confusable">
                <div class="conf-head">
                  <a class="plink" href={href('grammar', String(c.id))}>
                    <span class="ja pat">{c.pattern}</span>
                    {#if c.level}<span class="badge">N{c.level}</span>{/if}
                  </a>
                  <OriginBadge origin={c.origin} aiLabel="AI nối" />
                  <button class="btn link sm unlink" disabled={busy} onclick={() => unlink('confusable', c.id)}>Gỡ</button>
                </div>
                {#if c.explanation_vi}
                  <p class="contrast">{c.explanation_vi}</p>
                {:else}
                  <p class="hint">Bài so sánh hai mẫu đang chờ soạn.</p>
                {/if}
                {#if data.card}
                  {#each c.exercises as ex (ex.id)}
                    {@render practice(ex)}
                  {/each}
                {:else if c.exercises.length}
                  <p class="hint">Thêm mẫu vào lịch ôn để làm bài đối chiếu và được ghi lỗi.</p>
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

        <section class="card flat sec" style="order: 6">
          <details class="addlink-box">
            <summary>Thêm liên kết thủ công</summary>
            <form
              class="addlink"
              onsubmit={(e) => {
                e.preventDefault();
                if (linkTarget) link(linkKind, linkTarget);
              }}
            >
              <Segmented options={KIND_OPTIONS} value={linkKind} onchange={(v) => (linkKind = v)} label="Loại liên kết" minItem={130} />
              <select class="input" bind:value={linkTarget} aria-label="Mẫu cần nối">
                <option value="">Chọn mẫu…</option>
                {#each otherPatterns as g (g.id)}
                  <option value={g.id}>{g.pattern}{g.level ? ` (N${g.level})` : ''}</option>
                {/each}
              </select>
              <button class="btn" type="submit" disabled={busy || !linkTarget}>Thêm</button>
            </form>
          </details>
        </section>
      </div>
    </div>
  {/if}
</div>

<style>
  .gi {
    container-type: inline-size;
  }
  .back {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    min-height: 44px;
    margin: -8px 0 4px -6px;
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
  @media (hover: hover) and (pointer: fine) {
    .next-key {
      display: inline;
    }
  }

  /* Thêm liên kết */
  .addlink-box summary {
    display: flex;
    align-items: center;
    min-height: 44px;
    color: var(--theme);
    font-weight: 600;
    cursor: pointer;
  }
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

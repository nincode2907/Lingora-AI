<script>
  /**
   * Một mẫu ngữ pháp: giải thích tiếng Việt (sửa tay được, bản sửa tay luôn thắng khi AI soạn lại),
   * các mẫu «cần biết trước» (AI đề xuất, sếp thêm hoặc gỡ), các mẫu «dễ nhầm» kèm bài đối chiếu,
   * bài tập làm ngay (mẫu đã trong lịch ôn; chấm không cần AI, lượt làm được ghi như lượt ôn nên có
   * phân tích lỗi và «tính là đúng»), nhóm lỗi hay mắc và các câu sai gần đây.
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import { href } from '../router.js';
  import EditableField from '../components/EditableField.svelte';
  import ExerciseBody from '../components/ExerciseBody.svelte';
  import OriginBadge from '../components/OriginBadge.svelte';
  import OverrideBar from '../components/OverrideBar.svelte';
  import SourceDocs from '../components/SourceDocs.svelte';

  let { id } = $props();

  let data = $state(null);
  let error = $state('');
  let notice = $state('');
  let busy = $state(false);
  let all = $state([]);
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

  const STATUS_LABEL = {
    none: 'chưa học',
    learning: 'đang học',
    solid: 'đã vững',
  };
  const JOB_LABEL = {
    pending: 'đang chờ soạn',
    running: 'đang soạn',
    done: 'đã soạn',
    failed: 'soạn lỗi',
  };

  // Còn việc AI đang chờ hoặc đang chạy (và đã nối codex-server) thì tải lại định kỳ.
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

{#snippet practice(ex)}
  <div class="exercise">
    {#key `${ex.id}:${attempts[ex.id] ?? 0}`}
      <ExerciseBody data={ex} feedback={tried[ex.id] ?? null} {busy} onanswer={(r) => tryExercise(ex, r)} />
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
    {/if}
  </div>
{/snippet}

<p class="back"><a class="btn link" href="#/grammar">← Ngữ pháp</a></p>

{#if error}<p class="error">{error}</p>{/if}
{#if notice}<p class="muted small">{notice}</p>{/if}

{#if !data && !error}
  <p class="muted">Đang tải…</p>
{:else if data}
  <h1 class="ja">{data.pattern}</h1>
  <p class="sub">
    {#if data.level}<span class="badge">N{data.level}</span>{/if}
    {#if data.meanings_vi?.value?.length}
      {data.meanings_vi.value.join('; ')} <OriginBadge origin={data.meanings_vi.origin} />
    {:else if data.meaning_en}
      {data.meaning_en} <span class="muted small">(tiếng Anh, tạm)</span>
    {/if}
  </p>

  {#if !data.ai_enabled}
    <p class="ai off small">
      Chưa nối codex-server: giải thích và bài tập do {brand.features.coach} soạn sẽ hiện khi nối. Tự viết giải thích
      thì dùng được ngay; thêm vào lịch ôn vẫn ôn được bằng thẻ lật.
    </p>
  {/if}

  <div class="toolbar">
    <button class="btn primary" disabled={busy} onclick={schedule}>
      {data.card ? 'Đã trong lịch ôn' : 'Thêm vào lịch ôn'}
    </button>
    <button class="btn" disabled={busy} onclick={regenerate}>Soạn lại</button>
  </div>

  {#each [data.enrich_job, data.exercises_job] as j, i (i)}
    {#if j?.status === 'failed'}
      <p class="error small">
        {i === 0 ? 'Soạn giải thích' : 'Soạn bài tập'}: {j.error}
        <button class="btn link" disabled={busy} onclick={() => retry(j.id)}>Thử lại</button>
      </p>
    {:else if j && (j.status === 'pending' || j.status === 'running')}
      <p class="muted small">{i === 0 ? 'Giải thích' : 'Bài tập'}: {JOB_LABEL[j.status]}…</p>
    {/if}
  {/each}

  <SourceDocs documents={data.source_documents ?? []} />
  {#each data.doc_jobs ?? [] as j (j.id)}
    {#if j.status === 'failed'}
      <p class="error small">
        Soạn theo tài liệu: {j.error}
        <button class="btn link" disabled={busy} onclick={() => retry(j.id)}>Thử lại</button>
      </p>
    {:else if j.status === 'pending' || j.status === 'running'}
      <p class="muted small">Soạn nghĩa và ví dụ theo tài liệu: {JOB_LABEL[j.status]}…</p>
    {/if}
  {/each}

  <section class="card">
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
      <div class="label muted small">Câu ví dụ</div>
      {#each data.examples as ex (ex.id)}
        <div class="gexample">
          <div class="ja">{ex.text}</div>
          {#if ex.reading}<div class="ja muted small">{ex.reading}</div>{/if}
          <EditableField
            itemId={ex.id}
            field="translation_vi"
            value={ex.translation_vi?.value ?? ''}
            origin={ex.translation_vi?.origin ?? ''}
          />
        </div>
      {/each}
    {/if}
    {#if data.explanation_alt?.value}
      <div class="alt">
        <div class="label muted small">
          Cách giảng khác (soạn vì hay sai cùng một kiểu) <OriginBadge origin={data.explanation_alt.origin} />
        </div>
        <p>{data.explanation_alt.value}</p>
      </div>
    {/if}
  </section>

  <section class="card">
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
            <a class="ja" href={href('grammar', String(p.id))}>{p.pattern}</a>
            {#if p.level}<span class="badge">N{p.level}</span>{/if}
            <span class="muted small">{STATUS_LABEL[p.status]}</span>
            <OriginBadge origin={p.origin} aiLabel="AI đề xuất" />
            <button class="btn link" disabled={busy} onclick={() => unlink('prerequisite', p.id)}>Gỡ</button>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="muted small">Chưa có mẫu nào (AI đề xuất khi soạn xong, hoặc tự thêm).</p>
    {/if}
  </section>

  <section class="card">
    <h2>Dễ nhầm</h2>
    {#if data.confusables.length}
      {#each data.confusables as c (c.id)}
        <div class="confusable">
          <div>
            <a class="ja" href={href('grammar', String(c.id))}>{c.pattern}</a>
            {#if c.level}<span class="badge">N{c.level}</span>{/if}
            <OriginBadge origin={c.origin} aiLabel="AI nối" />
            <button class="btn link" disabled={busy} onclick={() => unlink('confusable', c.id)}>Gỡ</button>
          </div>
          {#if c.explanation_vi}
            <p class="contrast">{c.explanation_vi}</p>
          {:else}
            <p class="muted small">Bài so sánh hai mẫu đang chờ soạn.</p>
          {/if}
          {#if data.card}
            {#each c.exercises as ex (ex.id)}
              {@render practice(ex)}
            {/each}
          {:else if c.exercises.length}
            <p class="muted small">Thêm mẫu vào lịch ôn để làm bài đối chiếu và được ghi lỗi.</p>
          {/if}
        </div>
      {/each}
    {:else}
      <p class="muted small">
        Chưa có. Khi sếp trả lời nhầm giữa hai mẫu, {brand.features.coach} nối chúng ở đây, soạn bài so sánh và hẹn
        một câu kiểm tra lại vào ngày hôm sau.
      </p>
    {/if}
  </section>

  <section class="card">
    <h2>Thêm liên kết</h2>
    <form
      class="addlink"
      onsubmit={(e) => {
        e.preventDefault();
        if (linkTarget) link(linkKind, linkTarget);
      }}
    >
      <select bind:value={linkKind} aria-label="Loại liên kết">
        <option value="prerequisite">Cần biết trước</option>
        <option value="confusable">Dễ nhầm</option>
      </select>
      <select bind:value={linkTarget} aria-label="Mẫu cần nối">
        <option value="">Chọn mẫu…</option>
        {#each otherPatterns as g (g.id)}
          <option value={g.id}>{g.pattern}{g.level ? ` (N${g.level})` : ''}</option>
        {/each}
      </select>
      <button class="btn" type="submit" disabled={busy || !linkTarget}>Thêm</button>
    </form>
  </section>

  <section class="card">
    <h2>Bài tập</h2>
    {#if data.exercises.length}
      {#if data.card}
        <p class="muted small">
          Làm ở đây được ghi như một lượt ôn: tính vào lịch ôn, lỗi sai được phân tích và ghi vào «Lỗi hay mắc».
        </p>
        {#each data.exercises as ex (ex.id)}
          {@render practice(ex)}
        {/each}
      {:else}
        <p class="muted small">
          Có {data.exercises.length} bài. Bấm «Thêm vào lịch ôn» để làm bài tại đây: lượt làm được ghi lại để tính lịch
          ôn, tìm lỗi hay mắc và sửa khi bị chấm sai oan.
        </p>
      {/if}
    {:else}
      <p class="muted small">Chưa có bài tập (AI soạn ở nền, ít nhất ba dạng khác nhau).</p>
    {/if}
  </section>

  {#if data.errors.length || data.mistakes.length}
    <section class="card">
      <h2>Lỗi hay mắc</h2>
      {#if data.errors.length}
        <ul class="links">
          {#each data.errors as e (e.category)}
            <li>{e.label}: <strong>{e.count}</strong> lần</li>
          {/each}
        </ul>
      {/if}
      {#each data.mistakes as m (m.id)}
        <p class="small mistake">
          <span class="ja">{m.given}</span> → <span class="ja">{m.expected}</span>
          {#if m.status === 'analyzed'}
            <br /><span class="muted">{m.category_label}: {m.cause}</span>
          {:else if m.status === 'pending'}
            <br /><span class="muted">Đang chờ {brand.features.coach} phân tích nguyên nhân…</span>
          {:else}
            <br /><span class="muted">Đã tính là đúng.</span>
          {/if}
        </p>
      {/each}
    </section>
  {/if}
{/if}

<style>
  h1 {
    margin-bottom: 4px;
  }
  h2 {
    margin: 0 0 8px;
    font-size: 1.05rem;
  }
  .sub {
    margin: 0 0 10px;
  }
  .ai {
    background: #e7f6f1;
    border-radius: 10px;
    padding: 8px 10px;
  }
  .ai.off {
    background: #fff4dc;
  }
  .toolbar {
    display: flex;
    gap: 8px;
    margin: 10px 0;
  }
  section.card {
    margin-bottom: 12px;
  }
  .alt {
    margin-top: 10px;
    background: var(--bg);
    border-radius: 10px;
    padding: 8px 10px;
  }
  .alt p {
    margin: 4px 0 0;
    white-space: pre-wrap;
  }
  .warn {
    background: #fff4dc;
    border: 1px solid #f1d79c;
    border-radius: 10px;
    padding: 8px 10px;
  }
  .links {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }
  .links li {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .confusable {
    display: grid;
    gap: 8px;
    padding-bottom: 12px;
  }
  .contrast {
    margin: 0;
    white-space: pre-wrap;
  }
  .exercise {
    padding: 10px 0;
    border-top: 1px dashed var(--line);
  }
  .addlink {
    display: grid;
    gap: 8px;
  }
  select {
    min-height: 48px;
    border-radius: 12px;
    border: 1px solid var(--line);
    padding: 0 10px;
    font: inherit;
    background: var(--card);
  }
  .mistake {
    margin: 6px 0 0;
  }
  .gexample {
    margin: 8px 0;
    padding-left: 8px;
    border-left: 3px solid var(--theme);
  }
</style>

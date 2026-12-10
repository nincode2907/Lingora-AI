<script>
  /**
   * Khảo sát mục tiêu → bài dò nhanh (khoảng 20 câu chọn đáp án) → kết quả và đánh dấu hàng loạt →
   * màn hình chờ lập lộ trình (lộ trình chỉ chốt ở bước này, sau bài dò). Tải lại trang giữa chừng
   * thì mở lại đúng bước (onboarding.js). Cũng dùng để ĐỔI mục tiêu khi lộ trình đã chốt: form điền
   * sẵn, bắt buộc ghi lý do, và không có bài dò (bài dò đầu vào làm một lần).
   * Không gọi AI: lộ trình do app tự tính.
   */
  import { onMount } from 'svelte';
  import { api } from '../api.js';
  import { MODE_CHANGE, examMin, localToday, startState } from '../onboarding.js';

  const KINDS = [
    { code: 'jlpt', label: 'Thi JLPT' },
    { code: 'documents', label: 'Đọc tài liệu của tôi' },
    { code: 'general', label: 'Học chung' },
  ];
  const LEVELS = [5, 4, 3, 2, 1];

  let step = $state('loading'); // loading | form | placement | result | waiting
  let error = $state('');
  let busy = $state(false);

  let meta = $state(null); // /goal
  // Đổi mục tiêu (lộ trình đã chốt); `false` là khảo sát lần đầu, kể cả khi làm tiếp sau tải lại.
  let hasGoal = $state(false);
  // Mở lại sau khi đã nộp bài dò (tải lại trang trước khi lập lộ trình).
  let resumed = $state(false);

  // Form khảo sát
  let selfLevel = $state(5);
  let kind = $state('jlpt');
  let targetLevel = $state(4);
  let examDate = $state('');
  let minutes = $state(20);
  let skipped = $state([]);
  let reason = $state('');

  // Bài dò
  let test = $state(null);
  let index = $state(0);
  let answers = $state([]);
  let shownAt = 0;
  let outcome = $state(null);
  let bulkNote = $state('');
  let warnings = $state([]);

  const question = $derived(test?.questions[index] ?? null);

  onMount(async () => {
    try {
      meta = await api.goal();
      const g = meta.goal;
      const start = startState(meta);
      hasGoal = start.mode === MODE_CHANGE;
      if (g) {
        selfLevel = g.self_level ?? 5;
        kind = g.kind;
        targetLevel = g.target_level ?? 4;
        examDate = g.exam_date ?? '';
        minutes = g.minutes_per_day;
        skipped = [...g.skipped_skills];
      }
      resumed = start.step === 'result';
      step = start.step;
    } catch (e) {
      error = e.message;
      step = 'form';
    }
  });

  function toggleSkill(code) {
    skipped = skipped.includes(code) ? skipped.filter((c) => c !== code) : [...skipped, code];
  }

  const skipsAll = $derived(meta ? skipped.length >= meta.skills.length : false);

  function body() {
    return {
      kind,
      target_level: kind === 'jlpt' ? Number(targetLevel) : null,
      self_level: Number(selfLevel),
      exam_date: kind === 'jlpt' && examDate ? examDate : null,
      minutes_per_day: Number(minutes),
      skipped_skills: skipped,
      reason: reason.trim() || null,
    };
  }

  async function submitForm(e) {
    e.preventDefault();
    error = '';
    if (hasGoal && !reason.trim()) {
      error = 'Đổi mục tiêu cần ghi lý do (để xem lại trong lịch sử lộ trình).';
      return;
    }
    if (skipsAll) {
      error = 'Không thể tạm bỏ tất cả kỹ năng.';
      return;
    }
    busy = true;
    try {
      await api.setGoal(body());
      if (hasGoal) {
        await finishToRoadmap();
        return;
      }
      test = await api.placementStart(Number(selfLevel));
      index = 0;
      answers = [];
      step = test.questions.length ? 'placement' : 'result';
      if (!test.questions.length) outcome = null;
      shownAt = Date.now();
    } catch (err) {
      error = err.message;
    } finally {
      busy = false;
    }
  }

  async function choose(choice) {
    if (busy || !question) return;
    answers = [
      ...answers,
      { position: index, choice, response_ms: Math.min(Date.now() - shownAt, 600000) },
    ];
    if (index + 1 < test.questions.length) {
      index += 1;
      shownAt = Date.now();
      return;
    }
    busy = true;
    error = '';
    try {
      outcome = await api.placementSubmit(test.test_id, answers);
      step = 'result';
    } catch (err) {
      error = err.message;
      // Giữ các câu đã trả lời để nộp lại; lùi một câu để bấm lại câu cuối.
      answers = answers.slice(0, -1);
    } finally {
      busy = false;
    }
  }

  async function bulk(level) {
    busy = true;
    error = '';
    try {
      const r = await api.knownBulk(level);
      bulkNote =
        `N${level}: đánh dấu «đã biết» ${r.marked} mục, giữ nguyên ${r.kept} mục đã có trạng thái` +
        (r.gaps_kept ? ` và ${r.gaps_kept} mục trả lời sai (vẫn là lỗ hổng để lấp).` : '.');
      outcome = { ...outcome, suggest_bulk_levels: outcome.suggest_bulk_levels.filter((l) => l !== level) };
    } catch (err) {
      error = err.message;
    } finally {
      busy = false;
    }
  }

  // Màn hình chờ: lộ trình do app chốt và tính ngay lúc này, sau bài dò (không chờ AI).
  async function finishToRoadmap() {
    step = 'waiting';
    try {
      await api.finalizeRoadmap();
      const r = await api.roadmap();
      warnings = r.roadmap.warnings ?? [];
    } catch (err) {
      error = err.message;
    }
    location.hash = '#/roadmap';
  }
</script>

<h1>{hasGoal ? 'Đổi mục tiêu' : 'Khảo sát'}</h1>

{#if error}<p class="error">{error}</p>{/if}

{#if step === 'loading'}
  <p class="muted">Đang tải…</p>
{:else if step === 'form'}
  <form class="card form" onsubmit={submitForm}>
    <p class="muted small">
      {hasGoal
        ? 'Lộ trình sẽ được tính lại. Dữ liệu học và thành tựu giữ nguyên; bản lộ trình trước vẫn xem lại được.'
        : 'Vài câu hỏi để xếp lộ trình. Sau đó là bài dò khoảng 20 câu chọn đáp án.'}
    </p>

    <label>
      Trình độ tự đánh giá
      <select bind:value={selfLevel}>
        {#each LEVELS as l (l)}<option value={l}>N{l}</option>{/each}
      </select>
    </label>

    <label>
      Mục tiêu
      <select bind:value={kind}>
        {#each KINDS as k (k.code)}<option value={k.code}>{k.label}</option>{/each}
      </select>
    </label>

    {#if kind === 'jlpt'}
      <label>
        Cấp muốn đạt
        <select bind:value={targetLevel}>
          {#each LEVELS as l (l)}<option value={l}>N{l}</option>{/each}
        </select>
      </label>
      <label>
        Ngày thi (nếu có)
        <input type="date" min={examMin(meta?.goal?.exam_date, localToday())} bind:value={examDate} />
      </label>
    {/if}

    <label>
      Thời gian mỗi ngày (phút)
      <input
        type="number"
        inputmode="numeric"
        min={meta?.min_minutes ?? 5}
        max={meta?.max_minutes ?? 240}
        bind:value={minutes}
        required
      />
    </label>

    <fieldset>
      <legend>Kỹ năng tạm bỏ</legend>
      {#each meta?.skills ?? [] as s (s.code)}
        <label class="check">
          <input type="checkbox" checked={skipped.includes(s.code)} onchange={() => toggleSkill(s.code)} />
          {s.label}
        </label>
      {/each}
      {#if kind === 'jlpt' && skipped.length > 0}
        <p class="muted small">Thi JLPT mà bỏ hẳn một phần thi thì lộ trình sẽ có cảnh báo.</p>
      {/if}
    </fieldset>

    {#if hasGoal}
      <label>
        Lý do đổi (bắt buộc)
        <input type="text" maxlength="300" bind:value={reason} placeholder="Ví dụ: dời ngày thi" required />
      </label>
    {/if}

    <button class="btn primary block" type="submit" disabled={busy}>
      {hasGoal ? 'Lưu và tính lại lộ trình' : 'Tiếp tục: bài dò nhanh'}
    </button>
    {#if hasGoal}<a class="btn link" href="#/roadmap">Huỷ</a>{/if}
  </form>
{:else if step === 'placement' && question}
  <section class="card" aria-live="polite">
    <p class="muted small">Bài dò nhanh · câu {index + 1}/{test.questions.length}</p>
    <div class="bar" aria-hidden="true">
      <div class="fill" style:width="{Math.round((100 * index) / test.questions.length)}%"></div>
    </div>
    {#if test.note}<p class="muted small">{test.note}</p>{/if}
    <p class="prompt ja">{question.prompt}</p>
    {#if question.reading}<p class="muted ja center">{question.reading}</p>{/if}
    <p>{question.ask}</p>
    {#if question.hint}<p class="muted small">{question.hint}</p>{/if}
    <div class="options">
      {#each question.options as o (o)}
        <button class="btn block" type="button" disabled={busy} onclick={() => choose(o)}>{o}</button>
      {/each}
      <button class="btn link" type="button" disabled={busy} onclick={() => choose(null)}>Không biết</button>
    </div>
  </section>
{:else if step === 'result'}
  <section class="card">
    {#if outcome}
      <h2>Kết quả bài dò</h2>
      <p>
        Đúng <strong>{outcome.correct}/{outcome.total}</strong>. {outcome.known_marked} mục được ghi «biết từ trước»;
        {outcome.gaps} mục sai hiện thành lỗ hổng để lấp.
      </p>
      <div class="table-wrap">
        <table>
          <thead><tr><th>Cấp</th><th class="num">Đúng</th></tr></thead>
          <tbody>
            {#each outcome.by_level as l (l.level)}
              <tr><td>{l.level ? `N${l.level}` : 'Khác'}</td><td class="num">{l.correct}/{l.total}</td></tr>
            {/each}
          </tbody>
        </table>
      </div>
      {#if outcome.suggest_bulk_levels.length}
        <h2>Đánh dấu hàng loạt</h2>
        <p class="muted small">
          Các cấp này bạn gần như đúng hết. Đánh dấu «đã biết» thì các mục chưa học của cấp đó không hiện thành bài mới
          (vẫn được hỏi lại bằng câu dò). Mục vừa trả lời sai vẫn giữ là lỗ hổng.
        </p>
        {#each outcome.suggest_bulk_levels as l (l)}
          <button class="btn block" type="button" disabled={busy} onclick={() => bulk(l)}>
            Đánh dấu cả N{l} là đã biết
          </button>
        {/each}
      {/if}
      {#if bulkNote}<p class="muted small">{bulkNote}</p>{/if}
    {:else if resumed}
      <h2>Bài dò đã nộp</h2>
      <p class="muted">Kết quả bài dò đã ghi (mục đúng là «biết từ trước», mục sai là lỗ hổng). Bước cuối: lập lộ trình.</p>
    {:else}
      <h2>Chưa dựng được bài dò</h2>
      <p class="muted">{test?.note ?? 'Kho chưa đủ mục để dò.'} Vẫn lập lộ trình được.</p>
    {/if}
    <button class="btn primary block" type="button" disabled={busy} onclick={finishToRoadmap}>Lập lộ trình</button>
  </section>
{:else if step === 'waiting'}
  <section class="card center">
    <h2>Đang lập lộ trình…</h2>
    <p class="muted">App tính chặng, cột mốc và ngày dự kiến từ mục tiêu và kết quả bài dò.</p>
  </section>
{/if}

<style>
  .form {
    display: grid;
    gap: 14px;
  }
  label {
    display: grid;
    gap: 4px;
    font-weight: 600;
  }
  select,
  input[type='number'],
  input[type='date'],
  input[type='text'] {
    min-height: 44px;
    padding: 0 10px;
    font: inherit;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--card);
  }
  fieldset {
    border: 1px solid var(--line);
    border-radius: 10px;
    display: grid;
    gap: 6px;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 400;
  }
  .check input {
    width: 20px;
    height: 20px;
  }
  .bar {
    height: 6px;
    border-radius: 999px;
    background: var(--line);
    overflow: hidden;
  }
  .fill {
    height: 100%;
    background: var(--accent);
  }
  .prompt {
    font-size: 1.8rem;
    text-align: center;
    margin: 12px 0 4px;
  }
  .center {
    text-align: center;
  }
  .options {
    display: grid;
    gap: 8px;
  }
</style>

<script>
  /**
   * Khảo sát mục tiêu → bài dò nhanh (khoảng 20 câu chọn đáp án) → kết quả và đánh dấu hàng loạt →
   * màn hình chờ lập lộ trình (lộ trình chỉ chốt ở bước này, sau bài dò). Tải lại trang giữa chừng
   * thì mở lại đúng bước (onboarding.js). Cũng dùng để ĐỔI mục tiêu khi lộ trình đã chốt: form điền
   * sẵn, bắt buộc ghi lý do, và không có bài dò (bài dò đầu vào làm một lần).
   * Không gọi AI: lộ trình do app tự tính.
   */
  import { plainQuotes } from '../text-decode.js';
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import { MODE_CHANGE, examMin, localToday, startState } from '../onboarding.js';
  import { fullDay, goalHeadline } from '../dash-view.js';
  import { answerKeyAction } from '../answer-keys.js';

  const KINDS = [
    { code: 'jlpt', label: 'Thi JLPT' },
    { code: 'documents', label: 'Đọc tài liệu của tôi' },
    { code: 'general', label: 'Học chung' },
  ];
  const LEVELS = [5, 4, 3, 2, 1];
  const PRESETS = [10, 15, 20, 30, 45, 60];
  // Ba chặng của khảo sát lần đầu, hiện ở thanh bước.
  const STEPS = ['Mục tiêu', 'Bài dò', 'Lộ trình'];

  let step = $state('loading'); // loading | form | placement | result | waiting
  let error = $state('');
  let busy = $state(false);

  let meta = $state(null); // /goal
  // Đổi mục tiêu (lộ trình đã chốt); `false` là khảo sát lần đầu, kể cả khi làm tiếp sau tải lại.
  let hasGoal = $state(false);
  // Mở lại sau khi đã nộp bài dò (tải lại trang trước khi lập lộ trình).
  let resumed = $state(false);
  // Làm tiếp bài dò khi mục tiêu đã lưu: hiện tóm tắt mục tiêu và nút làm bài dò, không bắt điền lại form.
  let editing = $state(false);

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
  const resumeIntro = $derived(step === 'form' && !hasGoal && !editing && Boolean(meta?.goal) && meta.survey_pending === true && !meta.placement_done);
  const stepIndex = $derived(step === 'form' ? (resumeIntro ? 1 : 0) : step === 'placement' ? 1 : 2);
  const presets = $derived(
    PRESETS.filter((m) => m >= (meta?.min_minutes ?? 5) && m <= (meta?.max_minutes ?? 240)),
  );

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
      await beginPlacement();
    } catch (err) {
      error = err.message;
    } finally {
      busy = false;
    }
  }

  // Dựng bài dò và vào câu đầu (dùng cả khi làm tiếp với mục tiêu đã lưu).
  async function beginPlacement() {
    test = await api.placementStart(Number(selfLevel));
    index = 0;
    answers = [];
    step = test.questions.length ? 'placement' : 'result';
    if (!test.questions.length) outcome = null;
    shownAt = Date.now();
  }

  async function resumePlacement() {
    error = '';
    busy = true;
    try {
      await beginPlacement();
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

  // Bài dò: phím 1–9 chọn phương án, phím 0 là «Không biết» (bài dò không hiện kết quả từng câu).
  function onKey(e) {
    if (step !== 'placement' || !question) return;
    const act = answerKeyAction(e, {
      count: question.options.length,
      answered: false,
      busy,
      zero: true,
      blocked: !!document.getElementById('more-sheet'),
    });
    if (!act) return;
    e.preventDefault();
    choose(act.type === 'unknown' ? null : question.options[act.index]);
  }

  async function bulk(level) {
    busy = true;
    error = '';
    try {
      const r = await api.knownBulk(level);
      bulkNote =
        `N${level}: đánh dấu “đã biết” ${r.marked} mục, giữ nguyên ${r.kept} mục đã có trạng thái` +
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

<svelte:window onkeydown={onKey} />

<header class="page-head">
  <div>
    <h1>{hasGoal ? 'Đổi mục tiêu' : resumeIntro ? 'Làm tiếp khảo sát' : 'Khảo sát'}</h1>
    <p>
      {#if hasGoal}
        Lộ trình tính lại; dữ liệu học và thành tựu giữ nguyên, bản trước vẫn xem lại được.
      {:else if resumeIntro}
        Mục tiêu của sếp đã được lưu. Còn bài dò để {brand.features.path} xếp lộ trình.
      {:else}
        Vài câu hỏi để {brand.features.path} xếp lộ trình cho sếp.
      {/if}
    </p>
  </div>
</header>

{#if !hasGoal && step !== 'loading'}
  <ol class="steps" aria-label="Các bước khảo sát">
    {#each STEPS as label, i (label)}
      <li class:done={i < stepIndex} class:on={i === stepIndex} aria-current={i === stepIndex ? 'step' : undefined}>
        <span class="n">
          {#if i < stepIndex}
            <svg width="14" height="14" viewBox="0 0 14 14" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="M3 7.3 5.8 10 11 4.2" /></svg>
          {:else}{i + 1}{/if}
        </span>
        <span class="t">{label}</span>
      </li>
    {/each}
  </ol>
{/if}

{#if error}<p class="error">{error}</p>{/if}

{#if step === 'loading'}
  <div class="card stack-lg" aria-busy="true" aria-label="Đang tải">
    <div class="skeleton" style="height: 48px"></div>
    <div class="skeleton" style="height: 48px"></div>
    <div class="skeleton" style="height: 48px"></div>
    <div class="skeleton" style="height: 96px"></div>
  </div>
{:else if resumeIntro}
  <section class="card raised resume reveal">
    <p class="eyebrow">Mục tiêu đã lưu</p>
    <h2 class="goal-title">{goalHeadline(meta.goal)}</h2>
    <p class="muted goal-meta">
      {meta.goal.minutes_per_day} phút/ngày{meta.goal.exam_date ? ` · thi ngày ${fullDay(meta.goal.exam_date)}` : ''}{meta.goal.self_level ? ` · tự đánh giá N${meta.goal.self_level}` : ''}
    </p>
    <p class="why">
      Còn một bước: bài dò khoảng 20 câu chọn đáp án, để {brand.features.path} biết sếp đã nắm những gì. Không chắc thì chọn “Không biết”; kết quả chỉ để xếp lộ trình, không chấm điểm.
    </p>
    <div class="actions submit-row">
      <button class="btn primary lg go" type="button" disabled={busy} onclick={resumePlacement}>Làm bài dò (~20 câu)</button>
      <button class="btn link" type="button" disabled={busy} onclick={() => (editing = true)}>Sửa mục tiêu</button>
    </div>
  </section>
{:else if step === 'form'}
  <form class="card form reveal" onsubmit={submitForm}>
    <div class="field">
      <span class="label" id="lb-self">Trình độ tự đánh giá</span>
      <div class="chips lv" role="radiogroup" aria-labelledby="lb-self">
        {#each LEVELS as l (l)}
          <button type="button" role="radio" aria-checked={selfLevel === l} class="pick" class:on={selfLevel === l} onclick={() => (selfLevel = l)}>N{l}</button>
        {/each}
      </div>
    </div>

    <div class="field">
      <span class="label" id="lb-kind">Mục tiêu</span>
      <div class="seg" role="radiogroup" aria-labelledby="lb-kind" style="--n: {KINDS.length}; --w: {1 / KINDS.length}; --idx: {Math.max(0, KINDS.findIndex((k) => k.code === kind))}">
        {#each KINDS as k (k.code)}
          <button type="button" role="radio" aria-checked={kind === k.code} class:on={kind === k.code} onclick={() => (kind = k.code)}>{k.label}</button>
        {/each}
      </div>
    </div>

    {#if kind === 'jlpt'}
      <div class="pair">
        <div class="field">
          <span class="label" id="lb-target">Cấp muốn đạt</span>
          <div class="chips lv" role="radiogroup" aria-labelledby="lb-target">
            {#each LEVELS as l (l)}
              <button type="button" role="radio" aria-checked={targetLevel === l} class="pick" class:on={targetLevel === l} onclick={() => (targetLevel = l)}>N{l}</button>
            {/each}
          </div>
        </div>
        <div class="field">
          <label for="exam">Ngày thi (nếu có)</label>
          <input id="exam" type="date" min={examMin(meta?.goal?.exam_date, localToday())} bind:value={examDate} />
        </div>
      </div>
    {/if}

    <div class="field">
      <label for="mins">Thời gian mỗi ngày (phút)</label>
      <div class="mins-row">
        <div class="chips lv" style="--np: {presets.length}">
          {#each presets as m (m)}
            <button type="button" class="pick" class:on={Number(minutes) === m} onclick={() => (minutes = m)}>{m}</button>
          {/each}
        </div>
        <input
          id="mins"
          class="mins-input"
          type="number"
          inputmode="numeric"
          min={meta?.min_minutes ?? 5}
          max={meta?.max_minutes ?? 240}
          bind:value={minutes}
          required
        />
      </div>
    </div>

    <div class="field">
      <span class="label" id="lb-skills">Kỹ năng sẽ học <span class="faint">(chạm để tạm bỏ)</span></span>
      <div class="chips" role="group" aria-labelledby="lb-skills">
        {#each meta?.skills ?? [] as s (s.code)}
          {@const off = skipped.includes(s.code)}
          <button type="button" class="pick skill" class:off aria-pressed={!off} onclick={() => toggleSkill(s.code)}>
            <span class="mark" aria-hidden="true">{off ? '' : '✓'}</span>{s.label}
          </button>
        {/each}
      </div>
      {#if kind === 'jlpt' && skipped.length > 0}
        <p class="notice small">Thi JLPT mà bỏ hẳn một phần thi thì lộ trình sẽ có cảnh báo.</p>
      {/if}
    </div>

    {#if hasGoal}
      <div class="field">
        <label for="reason">Lý do đổi (bắt buộc)</label>
        <input id="reason" type="text" maxlength="300" bind:value={reason} placeholder="Ví dụ: dời ngày thi" required />
      </div>
    {/if}

    <div class="actions submit-row">
      <button class="btn primary lg go" type="submit" disabled={busy}>
        {hasGoal ? 'Lưu và tính lại lộ trình' : 'Tiếp tục: bài dò nhanh'}
      </button>
      {#if hasGoal}<a class="btn link" href="#/roadmap">Huỷ</a>{/if}
    </div>
  </form>
{:else if step === 'placement' && question}
  <section class="card" aria-live="polite">
    <div class="row between q-head">
      <span class="eyebrow">Bài dò nhanh</span>
      <span class="small muted">Câu <strong>{index + 1}</strong>/{test.questions.length}</span>
    </div>
    <div class="progress" style="--p: {index / test.questions.length}" aria-hidden="true"></div>
    {#if test.note}<p class="muted small note">{test.note}</p>{/if}
    {#key index}
      <div class="q reveal">
        <p class="prompt ja">{question.prompt}</p>
        {#if question.reading}<p class="muted ja center">{question.reading}</p>{/if}
        <p class="ask">{question.ask}</p>
        {#if question.hint}<p class="muted small center">{question.hint}</p>{/if}
        <div class="options">
          {#each question.options as o, i (i)}
            <button class="btn opt" type="button" disabled={busy} onclick={() => choose(o)}>
              <span class="opt-text">{plainQuotes(o)}</span>{#if i < 9}<kbd aria-hidden="true">{i + 1}</kbd>{/if}
            </button>
          {/each}
        </div>
        <div class="skip">
          <button class="btn link" type="button" disabled={busy} onclick={() => choose(null)}>Không biết <kbd aria-hidden="true">0</kbd></button>
        </div>
      </div>
    {/key}
  </section>
{:else if step === 'result'}
  <section class="card reveal">
    {#if outcome}
      <h2 class="first">Kết quả bài dò</h2>
      <div class="stats three">
        <div class="stat"><strong>{outcome.correct}/{outcome.total}</strong><span>câu đúng</span></div>
        <div class="stat"><strong>{outcome.known_marked}</strong><span>mục “biết từ trước”</span></div>
        <div class="stat"><strong>{outcome.gaps}</strong><span>lỗ hổng để lấp</span></div>
      </div>
      <ul class="levels">
        {#each outcome.by_level as l (l.level)}
          <li>
            <strong>{l.level ? `N${l.level}` : 'Khác'}</strong>
            <span class="progress" style="--p: {l.total ? l.correct / l.total : 0}"></span>
            <span class="muted small">{l.correct}/{l.total}</span>
          </li>
        {/each}
      </ul>
      {#if outcome.suggest_bulk_levels.length}
        <div class="panel bulk">
          <h3>Đánh dấu hàng loạt</h3>
          <p class="muted small">
            Các cấp này sếp gần như đúng hết. Đánh dấu “đã biết” thì mục chưa học của cấp đó không hiện thành bài mới
            (vẫn được hỏi lại bằng câu dò). Mục vừa trả lời sai vẫn là lỗ hổng.
          </p>
          <div class="actions">
            {#each outcome.suggest_bulk_levels as l (l)}
              <button class="btn soft" type="button" disabled={busy} onclick={() => bulk(l)}>Đánh dấu cả N{l} là đã biết</button>
            {/each}
          </div>
        </div>
      {/if}
      {#if bulkNote}<p class="muted small">{bulkNote}</p>{/if}
    {:else if resumed}
      <h2 class="first">Bài dò đã nộp</h2>
      <p class="muted">Kết quả đã ghi (mục đúng là “biết từ trước”, mục sai là lỗ hổng). Bước cuối: lập lộ trình.</p>
    {:else}
      <h2 class="first">Chưa dựng được bài dò</h2>
      <p class="muted">{test?.note ?? 'Kho chưa đủ mục để dò.'} Vẫn lập lộ trình được.</p>
    {/if}
    <div class="actions submit-row">
      <button class="btn primary lg go" type="button" disabled={busy} onclick={finishToRoadmap}>Lập lộ trình</button>
    </div>
  </section>
{:else if step === 'waiting'}
  <section class="card empty" aria-live="polite">
    <span class="spin" aria-hidden="true"></span>
    <h2>Đang lập lộ trình…</h2>
    <p>App tính chặng, cột mốc và ngày dự kiến từ mục tiêu và kết quả bài dò.</p>
  </section>
{/if}

<style>
  /* Thanh bước: chấm số nối bằng đường mảnh. */
  .steps {
    display: flex;
    list-style: none;
    margin: 0 0 20px;
    padding: 0;
  }
  .steps li {
    position: relative;
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-xs);
    font-weight: 600;
    color: var(--faint);
  }
  /* Đường nối tới bước trước. */
  .steps li + li::before {
    content: '';
    position: absolute;
    top: 15px;
    right: 50%;
    width: 100%;
    height: 2px;
    background: var(--line);
    z-index: 0;
  }
  .steps li.on::before,
  .steps li.done::before {
    background: var(--theme);
  }
  .steps .n {
    position: relative;
    z-index: 1;
    display: grid;
    place-items: center;
    width: 32px;
    height: 32px;
    border-radius: 50%;
    border: 2px solid var(--line-strong);
    background: var(--card);
    font-size: var(--fs-sm);
    transition:
      background-color var(--dur),
      border-color var(--dur),
      color var(--dur);
  }
  .steps li.on {
    color: var(--theme-ink);
  }
  .steps li.on .n {
    border-color: var(--theme);
    color: var(--theme);
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--theme) 14%, transparent);
  }
  .steps li.done {
    color: var(--muted);
  }
  .steps li.done .n {
    background: var(--theme);
    border-color: var(--theme);
    color: #fff;
  }

  .form {
    display: grid;
    gap: 22px;
  }
  .resume {
    display: grid;
    gap: 10px;
  }
  .resume > * {
    margin: 0;
  }
  .goal-title {
    font-size: var(--fs-2xl);
    letter-spacing: -0.02em;
  }
  .why {
    margin-top: 6px;
    line-height: 1.6;
  }
  .pair {
    display: grid;
    gap: 22px;
    align-items: start;
  }
  /* Dãy nút chọn một chia đều bề ngang. */
  .chips.lv {
    display: grid;
    grid-template-columns: repeat(var(--np, 5), minmax(0, 1fr));
    gap: 8px;
  }
  .chips.lv .pick {
    min-width: 0;
    padding: 0;
  }
  @media (min-width: 640px) {
    .pair {
      grid-template-columns: 1fr 1fr;
      gap: 20px;
    }
  }

  /* Nút chọn một: N5…N1, số phút, kỹ năng. */
  .pick {
    min-width: 52px;
    min-height: 44px;
    padding: 0 16px;
    border: 1px solid var(--line-strong);
    border-radius: 12px;
    background: var(--card);
    font: inherit;
    font-weight: 600;
    color: var(--text);
    cursor: pointer;
    transition:
      transform var(--dur-fast) var(--ease),
      background-color var(--dur-fast),
      border-color var(--dur-fast),
      color var(--dur-fast);
  }
  .pick:active {
    transform: scale(0.96);
  }
  @media (hover: hover) {
    .pick:not(.on):hover {
      border-color: var(--theme);
    }
  }
  .pick.on {
    background: var(--theme-soft);
    border-color: var(--theme);
    color: var(--theme-ink);
  }
  .skill {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }
  .skill .mark {
    display: inline-grid;
    place-items: center;
    width: 18px;
    height: 18px;
    border-radius: 50%;
    background: var(--theme);
    color: #fff;
    font-size: 11px;
    line-height: 1;
  }
  .skill.off {
    background: var(--surface-2);
    border-style: dashed;
    color: var(--faint);
    text-decoration: line-through;
  }
  .skill.off .mark {
    background: transparent;
    border: 2px solid var(--line-strong);
  }
  .field .notice {
    margin: 4px 0 0;
  }

  /* Phân đoạn chọn mục tiêu. */
  .seg {
    position: relative;
    display: grid;
    grid-template-columns: repeat(var(--n), 1fr);
    padding: 3px;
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
  .seg button {
    position: relative;
    min-height: 44px;
    padding: 0 6px;
    border: 0;
    border-radius: 11px;
    background: none;
    font: inherit;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--muted);
    cursor: pointer;
    transition: color var(--dur-fast);
  }
  .seg button.on {
    color: var(--theme-ink);
  }

  .mins-row {
    display: grid;
    gap: 10px;
  }
  .mins-input {
    max-width: 140px;
  }
  @media (min-width: 640px) {
    .mins-row {
      grid-template-columns: minmax(0, 1fr) 120px;
      align-items: start;
      gap: 20px;
    }
  }

  /* Nút chính: kín bề ngang trên điện thoại, vừa chữ trên màn rộng. */
  .submit-row {
    margin-top: 4px;
    flex-direction: column-reverse;
    align-items: stretch;
  }
  .go {
    width: 100%;
  }
  @media (min-width: 768px) {
    .submit-row {
      flex-direction: row;
      justify-content: flex-end;
    }
    .go {
      width: auto;
      min-width: 260px;
    }
  }

  /* Bài dò. */
  .q-head {
    margin-bottom: 8px;
  }
  .q-head .eyebrow {
    margin: 0;
  }
  .note {
    margin: 10px 0 0;
  }
  .q {
    padding-top: 12px;
  }
  .prompt {
    margin: 12px 0 4px;
    font-size: clamp(2rem, 8vw, 2.75rem);
    line-height: 1.2;
    text-align: center;
  }
  .center {
    text-align: center;
  }
  .ask {
    margin: 12px 0 16px;
    text-align: center;
    font-weight: 600;
  }
  .options {
    display: grid;
    gap: 10px;
  }
  @media (min-width: 640px) {
    .options {
      grid-template-columns: 1fr 1fr;
    }
  }
  .opt {
    min-height: 56px;
    padding: 10px 16px;
    font-size: var(--fs-lg);
    text-align: center;
  }
  /* Gợi ý phím tắt của bài dò: chỉ hiện trên máy có chuột và bàn phím. */
  .q kbd {
    display: none;
    min-width: 1.7em;
    margin-left: 8px;
    padding: 0 6px;
    border: 1px solid var(--line-strong);
    border-bottom-width: 2px;
    border-radius: 6px;
    color: var(--muted);
    font: inherit;
    font-size: var(--fs-xs);
    font-weight: 600;
    line-height: 1.5;
    text-align: center;
  }
  @media (hover: hover) and (pointer: fine) and (min-width: 768px) {
    .q kbd {
      display: inline-block;
    }
  }
  .skip {
    display: flex;
    justify-content: center;
    margin-top: 6px;
  }

  /* Kết quả. */
  h2.first {
    margin: 0 0 14px;
  }
  .stats.three {
    grid-template-columns: repeat(3, minmax(0, 1fr));
    margin-bottom: 18px;
  }
  .stats.three .stat strong {
    font-size: var(--fs-2xl);
    color: var(--theme);
  }
  .levels {
    list-style: none;
    margin: 0 0 18px;
    padding: 0;
    display: grid;
    gap: 10px;
  }
  .levels li {
    display: grid;
    grid-template-columns: 44px 1fr 48px;
    align-items: center;
    gap: 12px;
  }
  .levels .muted {
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  .bulk {
    margin-bottom: 16px;
  }
  .bulk h3 {
    margin: 0 0 6px;
  }

  /* Màn chờ. */
  .spin {
    width: 40px;
    height: 40px;
    margin-bottom: 8px;
    border-radius: 50%;
    border: 4px solid var(--theme-soft);
    border-top-color: var(--theme);
    animation: lg-spin 0.9s linear infinite;
  }
  @keyframes lg-spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>

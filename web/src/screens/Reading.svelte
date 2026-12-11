<script>
  /**
   * Đọc hiểu: một đoạn văn (Lingora Coach viết từ mục sếp đang học, hoặc trích nguyên văn tài liệu
   * của sếp) kèm 2–3 câu hỏi chọn đáp án. Nộp là chấm ngay; kết quả vào hồ sơ «Đọc hiểu», không tạo
   * thẻ ôn.
   */
  import { plainQuotes } from '../text-decode.js';
  import { onMount, tick } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import { href } from '../router.js';
  import AnswerOption from '../components/AnswerOption.svelte';
  import ResultBanner from '../components/ResultBanner.svelte';
  import { answerKeyAction, hotkeyLabel } from '../answer-keys.js';
  import { markChoices } from '../choice-mark.js';

  let next = $state(null);
  let error = $state('');
  let busy = $state(false);
  let choices = $state({});
  let answeredAt = $state({});
  let result = $state(null);
  let shownAt = 0;
  // Nút «Nộp bài»: chọn đủ câu thì tiêu điểm chuyển về đây, để Enter / Space nộp bài kể cả khi vừa
  // bấm chuột vào phương án (tiêu điểm ở lại nút phương án thì Enter sẽ chọn lại phương án đó).
  let submitBtn = $state(null);

  const POLL_MS = 5000;
  let timer = null;
  let closed = false;

  async function load() {
    error = '';
    result = null;
    choices = {};
    answeredAt = {};
    try {
      next = await api.readingNext();
      shownAt = Date.now();
    } catch (e) {
      error = e.message;
    }
    clearTimeout(timer);
    if (!closed && next?.status === 'pending' && next.ai_enabled) timer = setTimeout(load, POLL_MS);
  }

  onMount(() => {
    load();
    return () => {
      closed = true;
      clearTimeout(timer);
    };
  });

  function pick(qid, option) {
    if (result) return;
    choices = { ...choices, [qid]: option };
    answeredAt = { ...answeredAt, [qid]: Date.now() - shownAt };
    if (passage?.questions.every((q) => choices[q.id] !== undefined)) tick().then(() => submitBtn?.focus());
  }

  const passage = $derived(next?.passage ?? null);
  const answeredCount = $derived(passage ? passage.questions.filter((q) => choices[q.id] !== undefined).length : 0);
  const complete = $derived(passage ? passage.questions.every((q) => choices[q.id] !== undefined) : false);

  async function submit() {
    busy = true;
    error = '';
    try {
      result = await api.readingAnswer(passage.id, {
        response_ms: Math.max(0, Date.now() - shownAt),
        answers: passage.questions.map((q) => ({
          question_id: q.id,
          choice: choices[q.id],
          response_ms: Math.max(0, answeredAt[q.id] ?? 0),
        })),
      });
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  function verdict(qid) {
    return result?.answers.find((a) => a.question_id === qid) ?? null;
  }

  // Tô đúng/sai các phương án của một câu sau khi chấm.
  function marksOf(q) {
    const v = verdict(q.id);
    return v ? markChoices(q.options, { correct: v.correct, expected: v.expected, given: choices[q.id] }) : { marks: [], missing: '' };
  }

  // Phím 1–9 trả lời câu đầu tiên chưa chọn. Chọn đủ thì Enter / Space nộp bài; đã chấm thì sang bài tiếp.
  const activeQ = $derived(passage && !result ? (passage.questions.find((q) => choices[q.id] === undefined) ?? null) : null);
  function onKey(e) {
    if (!passage) return;
    const act = answerKeyAction(e, {
      count: activeQ?.options.length ?? 0,
      answered: !!result || complete,
      busy,
      blocked: !!document.getElementById('more-sheet'),
    });
    if (!act) return;
    e.preventDefault();
    if (act.type === 'choose') pick(activeQ.id, activeQ.options[act.index]);
    else if (result) load();
    else submit();
  }
</script>

<div class="page-head">
  <div>
    <h1>Đọc hiểu</h1>
    <p>Đọc một đoạn ngắn rồi trả lời vài câu hỏi. Kết quả vào hồ sơ kỹ năng, không tạo thẻ ôn.</p>
  </div>
</div>

<svelte:window onkeydown={onKey} />

{#if error}<p class="error reveal">{error}</p>{/if}

{#if !next && !error}
  <!-- Khung chờ đúng dáng bài đọc: đoạn văn rồi các câu hỏi. -->
  <div class="stack-lg" role="status" aria-label="Đang tải bài đọc">
    <div class="card raised">
      <div class="skeleton sk-title"></div>
      <div class="skeleton sk-line"></div>
      <div class="skeleton sk-line"></div>
      <div class="skeleton sk-line" style="width: 80%"></div>
      <div class="skeleton sk-line" style="width: 60%"></div>
    </div>
    <div class="card">
      <div class="skeleton sk-line" style="width: 70%"></div>
      <div class="skeleton" style="height: 52px; margin-top: 10px"></div>
      <div class="skeleton" style="height: 52px; margin-top: 8px"></div>
    </div>
  </div>
{/if}

{#if next && !passage}
  {#if next.status === 'pending'}
    <div class="card empty reveal">
      <div class="empty-icon" aria-hidden="true">{next.ai_enabled ? '…' : '!'}</div>
      {#if next.ai_enabled}
        <h2>{brand.features.coach} đang soạn bài đọc</h2>
        <p>Chờ một chút, bài sẽ tự hiện ra khi soạn xong.</p>
        <div class="skeleton wait-bar"></div>
      {:else}
        <h2>Chưa nối codex-server</h2>
        <p>Bài đọc mới sẽ được soạn khi nối. Bài đã soạn trước vẫn làm được.</p>
      {/if}
    </div>
  {:else}
    <div class="card empty reveal">
      <div class="empty-icon" aria-hidden="true">📖</div>
      <h2>Chưa có chất liệu cho bài đọc</h2>
      <p>Học vài từ hoặc mẫu ngữ pháp, hoặc nhập một tài liệu, rồi quay lại đây.</p>
      <div class="actions">
        <a class="btn primary" href="#/lessons">Mở Bài học</a>
        <a class="btn" href="#/documents">Nhập tài liệu</a>
      </div>
    </div>
  {/if}
{/if}

{#if passage}
  {#key passage.id}
    <div class="stack-lg">
      <article class="card raised passage reveal">
        <p class="eyebrow">Đoạn văn</p>
        <h2 class="ja">{passage.title}</h2>
        {#if passage.document}
          <p class="small muted">
            Trích từ tài liệu <a href={href('document', passage.document.id)}>{passage.document.title}</a>
          </p>
        {:else}
          <p class="small muted">Đoạn văn dùng từ và mẫu sếp đang học.</p>
        {/if}
        <p class="ja text">{passage.body}</p>
      </article>

      <ol class="questions">
        {#each passage.questions as q, n (q.id)}
          {@const v = verdict(q.id)}
          {@const m = marksOf(q)}
          <li class="card question reveal" class:active={activeQ?.id === q.id} style="--i: {n + 1}">
            <div class="qhead">
              <span class="qno" aria-hidden="true">{n + 1}</span>
              <div>
                <p class="ja stem">{q.stem}</p>
                {#if q.hint_vi}<p class="small muted">{q.hint_vi}</p>{/if}
              </div>
            </div>
            <div class="options">
              {#each q.options as opt, i (opt)}
                <AnswerOption
                  ja
                  selected={!result && choices[q.id] === opt}
                  right={m.marks[i] === 'right'}
                  wrong={m.marks[i] === 'wrong'}
                  dim={m.marks[i] === 'dim'}
                  disabled={!!result}
                  hotkey={activeQ?.id === q.id ? hotkeyLabel(i) : ''}
                  onclick={() => pick(q.id, opt)}
                >
                  {plainQuotes(opt)}
                </AnswerOption>
              {/each}
            </div>
            {#if v}
              {#if v.correct}
                <ResultBanner ok title="Đúng rồi." />
              {:else}
                <!-- Phương án đúng đã được tô ✓ nên chỉ một dòng; không phương án nào khớp thì nhắc đáp án. -->
                {#if m.missing}
                  <ResultBanner title="Chưa đúng. Đáp án:"><span class="ja">{m.missing}</span></ResultBanner>
                {:else}
                  <ResultBanner title="Chưa đúng." />
                {/if}
              {/if}
            {/if}
          </li>
        {/each}
      </ol>

      {#if result}
        <section class="card raised score reveal">
          <div class="score-no" class:perfect={result.correct === result.total}>
            <span class="num-xl">{result.correct}/{result.total}</span>
          </div>
          <div>
            <h2>Đúng {result.correct}/{result.total} câu</h2>
            {#if result.translation_vi}
              <details>
                <summary>Bản dịch tiếng Việt</summary>
                <p class="translation">{result.translation_vi}</p>
              </details>
            {/if}
          </div>
        </section>
        <button class="btn primary lg block" type="button" onclick={load}>Bài tiếp <kbd class="onprimary">Enter</kbd></button>
      {:else}
        <div class="submit">
          <p class="small muted">Đã chọn {answeredCount}/{passage.questions.length} câu</p>
          <button bind:this={submitBtn} class="btn primary lg block" type="button" disabled={!complete || busy} onclick={submit}>
            {busy ? 'Đang chấm…' : 'Nộp bài'}
            {#if complete && !busy}<kbd class="onprimary">Enter</kbd>{/if}
          </button>
        </div>
      {/if}
    </div>
  {/key}
{/if}

<style>
  .passage h2 {
    margin: 0 0 4px;
    font-size: var(--fs-xl);
  }
  .text {
    margin: 14px 0 0;
    padding-top: 14px;
    border-top: 1px solid var(--line);
    font-size: 1.2rem;
    line-height: 2;
    white-space: pre-wrap;
  }
  .questions {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 14px;
  }
  .question {
    display: grid;
    gap: 12px;
  }
  .qhead {
    display: flex;
    gap: 12px;
    align-items: flex-start;
  }
  .qhead p {
    margin: 0;
  }
  .qno {
    flex: none;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-size: var(--fs-sm);
    font-weight: 700;
  }
  .stem {
    font-size: 1.15rem;
    font-weight: 600;
    line-height: 1.5;
  }
  .options {
    display: grid;
    gap: 8px;
  }
  .score {
    display: flex;
    align-items: center;
    gap: 18px;
  }
  .score h2 {
    margin: 0 0 4px;
  }
  .score-no {
    flex: none;
    display: grid;
    place-items: center;
    min-width: 92px;
    height: 76px;
    padding: 0 14px;
    border-radius: var(--radius);
    background: var(--warn-soft);
    color: var(--warn);
    animation: lg-scale-in var(--dur-slow) var(--ease-spring) backwards;
  }
  .score-no.perfect {
    background: var(--theme-soft);
    color: var(--theme-ink);
  }
  .translation {
    margin: 8px 0 0;
    color: var(--muted);
  }
  summary {
    cursor: pointer;
    min-height: 44px;
    display: flex;
    align-items: center;
    color: var(--theme);
    font-weight: 600;
  }
  .submit {
    display: grid;
    gap: 8px;
    text-align: center;
  }
  .submit p {
    margin: 0;
  }
  /* Câu đang nhận phím 1–9 (câu đầu tiên chưa chọn): viền nhẹ màu chủ đạo, chỉ trên máy có bàn phím. */
  @media (hover: hover) and (pointer: fine) {
    .question.active {
      box-shadow: 0 0 0 2px color-mix(in srgb, var(--theme) 30%, transparent), var(--shadow);
    }
  }
  kbd {
    display: none;
    min-width: 1.7em;
    margin-left: 4px;
    padding: 0 6px;
    border: 1px solid rgba(255, 255, 255, 0.55);
    border-bottom-width: 2px;
    border-radius: 6px;
    font: inherit;
    font-size: var(--fs-xs);
    font-weight: 600;
    line-height: 1.5;
    opacity: 0.85;
  }
  @media (hover: hover) and (pointer: fine) {
    kbd {
      display: inline-block;
    }
  }
  .wait-bar {
    width: 180px;
    height: 8px;
    margin-top: 8px;
    border-radius: 999px;
  }
  @media (max-width: 767.98px) {
    .submit {
      position: sticky;
      bottom: calc(var(--tabbar-space) + 8px);
      z-index: 2;
      padding: 10px 0 2px;
      background: linear-gradient(to top, var(--bg) 78%, transparent);
    }
  }
</style>

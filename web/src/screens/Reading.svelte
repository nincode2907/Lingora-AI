<script>
  /**
   * Đọc hiểu: một đoạn văn (Lingora Coach viết từ mục sếp đang học, hoặc trích nguyên văn tài liệu
   * của sếp) kèm 2–3 câu hỏi chọn đáp án. Nộp là chấm ngay; kết quả vào hồ sơ «Đọc hiểu», không tạo
   * thẻ ôn.
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import { href } from '../router.js';

  let next = $state(null);
  let error = $state('');
  let busy = $state(false);
  let choices = $state({});
  let answeredAt = $state({});
  let result = $state(null);
  let shownAt = 0;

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
  }

  const passage = $derived(next?.passage ?? null);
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
</script>

<h1>Đọc hiểu</h1>

{#if error}<p class="error">{error}</p>{/if}

{#if next && !passage}
  {#if next.status === 'pending'}
    <p class="ai small" class:off={!next.ai_enabled}>
      {#if next.ai_enabled}
        {brand.features.coach} đang soạn bài đọc, chờ một chút…
      {:else}
        Chưa nối codex-server: bài đọc mới sẽ được soạn khi nối. Bài đã soạn trước vẫn làm được.
      {/if}
    </p>
  {:else}
    <p class="muted">
      Chưa có chất liệu cho bài đọc: sếp học vài từ hoặc mẫu (<a href="#/lessons">Bài học</a>) hoặc
      nhập một tài liệu (<a href="#/documents">Tài liệu</a>).
    </p>
  {/if}
{/if}

{#if passage}
  <article class="card">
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
    {#each passage.questions as q (q.id)}
      {@const v = verdict(q.id)}
      <li class="card">
        <p class="ja stem">{q.stem}</p>
        {#if q.hint_vi}<p class="small muted">{q.hint_vi}</p>{/if}
        <div class="options">
          {#each q.options as opt (opt)}
            <button
              type="button"
              class="btn opt ja"
              class:chosen={choices[q.id] === opt}
              class:right={v && opt === v.expected}
              class:wrong={v && !v.correct && choices[q.id] === opt}
              disabled={!!result}
              onclick={() => pick(q.id, opt)}
            >
              {opt}
            </button>
          {/each}
        </div>
        {#if v}
          <p class="small" class:ok={v.correct} class:error={!v.correct}>
            {v.correct ? 'Đúng' : `Chưa đúng — đáp án: ${v.expected}`}
          </p>
        {/if}
      </li>
    {/each}
  </ol>

  {#if result}
    <section class="card">
      <p><strong>Đúng {result.correct}/{result.total} câu.</strong></p>
      {#if result.translation_vi}
        <details>
          <summary>Bản dịch tiếng Việt</summary>
          <p>{result.translation_vi}</p>
        </details>
      {/if}
    </section>
    <button class="btn primary block" type="button" onclick={load}>Bài tiếp</button>
  {:else}
    <button class="btn primary block" type="button" disabled={!complete || busy} onclick={submit}>
      {busy ? 'Đang chấm…' : 'Nộp bài'}
    </button>
  {/if}
{/if}

<style>
  .text {
    font-size: 1.15rem;
    line-height: 1.9;
    white-space: pre-wrap;
  }
  .questions {
    margin: 12px 0;
    padding-left: 1.2rem;
    display: grid;
    gap: 8px;
  }
  .stem {
    font-size: 1.05rem;
    margin: 0 0 6px;
  }
  .options {
    display: grid;
    gap: 6px;
  }
  .opt {
    justify-content: flex-start;
    text-align: left;
  }
  .opt.chosen {
    border-color: var(--theme);
    outline: 2px solid var(--theme);
  }
  .opt.right {
    border-color: var(--theme);
    color: var(--theme);
  }
  .opt.wrong {
    border-color: var(--danger);
    color: var(--danger);
  }
  .ok {
    color: var(--theme);
  }
  .ai.off {
    color: var(--muted);
  }
</style>

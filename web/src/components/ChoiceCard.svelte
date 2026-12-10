<script>
  /**
   * «Chọn nghĩa»: hiện từ, sếp chọn một trong các nghĩa (máy chủ soạn phương án từ nghĩa đã lưu và
   * chấm). Có kết quả thì tô phương án đúng và phương án đã chọn.
   */
  let { card, feedback = null, busy = false, onchoose } = $props();

  const word = $derived(card.word);
  const kanaOnly = $derived(word.written === word.reading);
  const correctSet = $derived(new Set((feedback?.expected ?? '').split('; ').filter(Boolean)));
</script>

<div class="card choice">
  <div class="meta">
    <span class="badge">Chọn nghĩa</span>
    {#if word.jlpt_level}<span class="badge">N{word.jlpt_level}</span>{/if}
  </div>
  <div class="front">
    {#if !kanaOnly}<div class="reading ja">{word.reading}</div>{/if}
    <div class="written ja">{word.written}</div>
    <p class="muted">Từ này nghĩa là gì?</p>
  </div>
  <div class="options">
    {#each card.exercise.options as opt, i (i)}
      <button
        class="btn option"
        class:right={feedback && correctSet.has(opt)}
        class:wrong={feedback && !feedback.correct && feedback.given === opt}
        disabled={busy || !!feedback}
        onclick={() => onchoose(opt)}
      >
        {opt}
      </button>
    {/each}
  </div>
  {#if feedback}
    <p class="result" class:ok={feedback.correct}>
      {feedback.correct ? 'Đúng.' : `Chưa đúng. Nghĩa: ${feedback.expected}`}
    </p>
  {/if}
</div>

<style>
  .choice {
    display: grid;
    gap: 12px;
  }
  .meta {
    display: flex;
    gap: 6px;
  }
  .front {
    text-align: center;
  }
  .reading {
    color: var(--muted);
  }
  .written {
    font-size: 2.6rem;
    font-weight: 600;
  }
  .front p {
    margin: 4px 0 0;
  }
  .options {
    display: grid;
    gap: 8px;
  }
  .option {
    justify-content: flex-start;
    text-align: left;
    font-weight: 500;
    padding: 10px 14px;
    height: auto;
  }
  .option:disabled {
    opacity: 1;
  }
  .option.right {
    border-color: var(--theme);
    background: #e7f6f1;
    animation: lg-pop var(--dur-slow) var(--ease);
  }
  .option.wrong {
    border-color: var(--danger);
    background: #fdeceb;
    animation: lg-shake var(--dur-slow) var(--ease);
  }
  .result {
    margin: 0;
    color: var(--danger);
    font-weight: 600;
    animation: lg-rise var(--dur) var(--ease) backwards;
  }
  .result.ok {
    color: var(--theme);
  }
</style>

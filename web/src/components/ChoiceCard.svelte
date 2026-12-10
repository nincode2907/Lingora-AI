<script>
  /**
   * «Chọn nghĩa»: hiện từ, sếp chọn một trong các nghĩa (máy chủ soạn phương án từ nghĩa đã lưu và
   * chấm). Có kết quả thì tô phương án đúng và phương án đã chọn.
   */
  import AnswerOption from './AnswerOption.svelte';
  import ResultBanner from './ResultBanner.svelte';

  let { card, feedback = null, busy = false, onchoose } = $props();

  const word = $derived(card.word);
  const kanaOnly = $derived(word.written === word.reading);
  const long = $derived([...word.written].length > 4);
  const correctSet = $derived(new Set((feedback?.expected ?? '').split('; ').filter(Boolean)));
</script>

<div class="card raised choice" class:ok={feedback?.correct} class:bad={feedback && !feedback.correct}>
  <div class="meta">
    <span class="badge">Chọn nghĩa</span>
    {#if word.jlpt_level}<span class="badge">N{word.jlpt_level}</span>{/if}
  </div>
  <div class="front">
    {#if !kanaOnly}<div class="reading ja">{word.reading}</div>{/if}
    <div class="written ja" class:long>{word.written}</div>
    <p class="muted">Từ này nghĩa là gì?</p>
  </div>
  <div class="options">
    {#each card.exercise.options as opt, i (i)}
      <AnswerOption
        right={!!feedback && correctSet.has(opt)}
        wrong={!!feedback && !feedback.correct && feedback.given === opt}
        dim={!!feedback && !correctSet.has(opt) && feedback.given !== opt}
        disabled={busy || !!feedback}
        onclick={() => onchoose(opt)}
      >
        {opt}
      </AnswerOption>
    {/each}
  </div>
  {#if feedback}
    {#if feedback.correct}
      <ResultBanner ok title="Đúng rồi." />
    {:else}
      <ResultBanner title="Chưa đúng">Nghĩa: {feedback.expected}</ResultBanner>
    {/if}
  {/if}
</div>

<style>
  .choice {
    display: grid;
    gap: 14px;
    transition: border-color var(--dur), box-shadow var(--dur);
  }
  .choice.ok {
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--theme) 40%, transparent), var(--shadow);
  }
  .choice.bad {
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--danger) 35%, transparent), var(--shadow);
  }
  .meta {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .front {
    display: grid;
    justify-items: center;
    gap: 2px;
    padding: 10px 0 6px;
    text-align: center;
  }
  .reading {
    color: var(--muted);
    font-size: var(--fs-lg);
    letter-spacing: 0.04em;
  }
  .written {
    font-size: clamp(2.75rem, 12vw, 4rem);
    font-weight: 600;
    line-height: 1.15;
    word-break: keep-all;
    text-wrap: balance;
  }
  .written.long {
    font-size: clamp(2rem, 8vw, 2.6rem);
  }
  .front p {
    margin: 6px 0 0;
  }
  .options {
    display: grid;
    gap: 8px;
  }
</style>

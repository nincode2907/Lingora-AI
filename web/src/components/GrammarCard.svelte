<script>
  /**
   * Thẻ ôn «dùng trong câu» của một mẫu ngữ pháp: bài tập dựng sẵn (chọn đáp án, điền chỗ trống,
   * sắp xếp câu, ghép cặp), máy chủ chấm ngay không chờ AI. Chưa trả lời thì không lộ tên mẫu để
   * khỏi gợi đáp án; trả lời xong hiện mẫu, nghĩa và giải thích.
   */
  import { href } from '../router.js';
  import ExerciseBody from './ExerciseBody.svelte';

  let { card, feedback = null, busy = false, onanswer } = $props();

  const grammar = $derived(card.grammar);
  const vi = $derived(grammar?.meanings_vi?.value?.length ? grammar.meanings_vi.value : null);
  const recheck = $derived(card.exercise?.recheck_id != null);
</script>

<div class="card grammar-card">
  <div class="meta">
    <span class="badge">Dùng trong câu</span>
    {#if grammar?.level}<span class="badge">N{grammar.level}</span>{/if}
    {#if recheck}<span class="badge">Kiểm tra lại: hai mẫu dễ nhầm</span>{/if}
  </div>
  {#key card.exercise.exercise_id}
    <ExerciseBody data={card.exercise.data} {feedback} {busy} {onanswer} />
  {/key}
  {#if feedback && grammar}
    <div class="after">
      <div class="pattern ja">{grammar.pattern}</div>
      {#if vi}
        <div>{vi.join('; ')}</div>
      {:else if grammar.meaning_en}
        <div>{grammar.meaning_en} <span class="muted small">(tiếng Anh, tạm)</span></div>
      {/if}
      {#if grammar.explanation_vi?.value}
        <p class="muted small explain">{grammar.explanation_vi.value}</p>
      {/if}
      <a class="small" href={href('grammar', String(grammar.id))}>Xem mẫu này</a>
    </div>
  {/if}
</div>

<style>
  .grammar-card {
    display: grid;
    gap: 12px;
  }
  .meta {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .after {
    animation: lg-rise var(--dur) var(--ease) backwards;
    display: grid;
    gap: 4px;
    padding-top: 10px;
    border-top: 1px dashed var(--line);
  }
  .pattern {
    font-size: 1.4rem;
    font-weight: 600;
  }
  .explain {
    margin: 0;
    white-space: pre-wrap;
  }
</style>

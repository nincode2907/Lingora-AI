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

<div class="card raised grammar-card">
  <div class="meta">
    <span class="badge">Dùng trong câu</span>
    {#if grammar?.level}<span class="badge">N{grammar.level}</span>{/if}
    {#if recheck}<span class="badge warn">Kiểm tra lại: hai mẫu dễ nhầm</span>{/if}
  </div>
  {#key card.exercise.exercise_id}
    <ExerciseBody data={card.exercise.data} {feedback} {busy} {onanswer} />
  {/key}
  {#if feedback && grammar}
    <div class="after panel">
      <div class="eyebrow">Mẫu ngữ pháp</div>
      <div class="pattern ja">{grammar.pattern}</div>
      {#if vi}
        <div class="vi">{vi.join('; ')}</div>
      {:else if grammar.meaning_en}
        <div class="vi">{grammar.meaning_en} <span class="muted small">(tiếng Anh, tạm)</span></div>
      {/if}
      {#if grammar.explanation_vi?.value}
        <p class="muted small explain">{grammar.explanation_vi.value}</p>
      {/if}
      <a class="more small" href={href('grammar', String(grammar.id))}>Xem mẫu này</a>
    </div>
  {/if}
</div>

<style>
  .grammar-card {
    display: grid;
    gap: 14px;
  }
  .meta {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .after {
    animation: lg-rise var(--dur) var(--ease-out) 120ms backwards;
    display: grid;
    gap: 2px;
  }
  .after .eyebrow {
    margin: 0;
  }
  .pattern {
    font-size: var(--fs-xl);
    font-weight: 650;
  }
  .vi {
    font-weight: 600;
  }
  .explain {
    margin: 4px 0 0;
    white-space: pre-wrap;
  }
  .more {
    display: inline-flex;
    align-items: center;
    min-height: 44px;
    font-weight: 600;
    text-decoration: none;
  }
</style>

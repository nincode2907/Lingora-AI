<script>
  /**
   * «Điền từ vào câu» của thẻ «nhìn nghĩa nhớ từ»: câu ví dụ đã lưu của từ, từ đó để trống. Bản dịch và
   * nghĩa của từ hiện sẵn, vì chỗ trống trong câu tiếng Nhật thường nhận nhiều từ. Máy chủ dựng và chấm
   * bằng dữ liệu đã lưu; nhận cả chữ Hán lẫn kana.
   */
  import FillBadge from './FillBadge.svelte';
  import ExerciseBody from './ExerciseBody.svelte';

  let { card, feedback = null, busy = false, onanswer, ladder = null, nudge = '' } = $props();

  const word = $derived(card.word);
  const meaning = $derived((word?.meanings_vi?.value ?? word?.meanings ?? []).slice(0, 2).join('; '));
</script>

<div class="card raised word-cloze" data-testid="word-cloze">
  <div class="meta">
    <span class="badge">Điền từ vào câu</span>
    {#if word?.jlpt_level}<span class="badge">N{word.jlpt_level}</span>{/if}
    <FillBadge {card} />
  </div>
  <div class="ask">
    <p class="vi">{card.exercise.translation_vi}</p>
    {#if meaning}<p class="muted small">Từ cần điền: “{meaning}”. Điền đúng dạng đứng được trong câu.</p>{/if}
  </div>
  {#key card.card_id}
    <ExerciseBody data={card.exercise.data} {feedback} {busy} {onanswer} {ladder} focus support={card.exercise.support ?? []} />
  {/key}
  {#if nudge && !feedback}<p class="notice small" role="status" data-testid="word-cloze-nudge">{nudge}</p>{/if}
  <!-- Sai thì đáp án đã nằm trong khung kết quả; đúng (nhất là khi gõ bằng kana) thì cho thấy chữ viết của từ. -->
  {#if feedback?.correct}
    <p class="after ja" data-testid="word-cloze-answer">{feedback.expected}</p>
  {/if}
</div>

<style>
  .word-cloze {
    display: grid;
    gap: 14px;
  }
  .meta {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }
  .ask {
    display: grid;
    gap: 2px;
  }
  .ask p {
    margin: 0;
  }
  .notice {
    margin: 0;
  }
  .after {
    margin: 0;
    font-size: var(--fs-lg);
  }
  .vi {
    font-weight: 600;
  }
</style>

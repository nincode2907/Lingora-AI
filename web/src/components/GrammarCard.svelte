<script>
  import FillBadge from './FillBadge.svelte';
  /**
   * Thẻ ôn «dùng trong câu» của một mẫu ngữ pháp: bài tập dựng sẵn (chọn đáp án, điền chỗ trống,
   * sắp xếp câu, ghép cặp), máy chủ chấm ngay không chờ AI. Chưa trả lời thì không lộ tên mẫu để
   * khỏi gợi đáp án; trả lời xong hiện mẫu, nghĩa và giải thích.
   */
  import { vietSlots } from '../lesson-view.js';
  import { href } from '../router.js';
  import ExerciseBody from './ExerciseBody.svelte';
  import AiNote from './AiNote.svelte';
  import { aiFieldsOfGrammar } from '../ai-origin.js';
  import { patternName } from '../grammar-view.js';

  let { card, feedback = null, busy = false, onanswer, ladder = null, hotkeys = false } = $props();

  const grammar = $derived(card.grammar);
  const name = $derived(grammar ? patternName(grammar.pattern, grammar.label_vi) : '');
  const vi = $derived(grammar?.meanings_vi?.value?.length ? grammar.meanings_vi.value : null);
  // Bước đối chiếu cặp dễ nhầm (do code xếp sau khi sai): «Phân biệt với 〜で».
  const contrast = $derived(card.contrast_with ?? null);
  // Một dòng «do Lingora Coach soạn» cho phần nghĩa và giải thích hiện sau khi trả lời.
  const aiFields = $derived(aiFieldsOfGrammar(grammar).filter((f) => f !== 'cách giảng khác'));
  const recheck = $derived(card.exercise?.recheck_id != null && !contrast);
</script>

<div class="card raised grammar-card">
  <div class="meta">
    <span class="badge">Dùng trong câu</span>
    {#if grammar?.level}<span class="badge">N{grammar.level}</span>{/if}
    {#if recheck}<span class="badge warn">Kiểm tra lại: hai mẫu dễ nhầm</span>{/if}
    <FillBadge {card} />
  </div>
  {#if contrast}
    <p class="contrast-head" data-testid="contrast-head">
      <span class="muted small">Phân biệt với</span> <strong class="ja">{contrast.text}</strong>
    </p>
  {/if}
  {#key card.card_id}
    <!-- Từ ngoài mục tiêu trong đề không thành rào cản trả lời: chú thích ngay trên chữ (rê chuột, nhấn giữ). -->
    <ExerciseBody data={card.exercise.data} {feedback} {busy} {onanswer} {ladder} {hotkeys} support={card.exercise.support ?? []} />
  {/key}
  <!-- Mẫu được hé lộ sau khi trả lời: một dòng gọn. Khối giải thích lớn chỉ hiện khi đã có giải thích lưu sẵn. -->
  {#if feedback && grammar}
    <div class="after reveal">
      <div class="line">
        <span class="pattern ja">{name}</span>
        {#if vi}
          <span class="vi">{vi.join('; ')}</span>
        {:else if grammar.meaning_en}
          <span class="vi">{grammar.meaning_en} <span class="muted small">(tiếng Anh, tạm)</span></span>
        {/if}
      </div>
      {#if feedback.errorReasonVi}
        <p class="panel feedback-vi" data-testid="error-reason-vi"><strong>Chỗ sai:</strong> {feedback.errorReasonVi}</p>
      {/if}
      {#if feedback.feedbackVi}
        <p class="panel feedback-vi" data-testid="feedback-vi">{feedback.feedbackVi}</p>
      {/if}
      {#if card.mode === 'intervene' && card.intervene?.method === 'alternate' && grammar.explanation_alt?.value}
        <!-- Coach can thiệp, vòng đổi cách: cách giảng khác đã lưu thay cho lời giảng đã đọc nhiều lần. -->
        <div class="panel explain" data-testid="reteach-alt">
          <span class="muted small">Em giảng theo cách khác</span>
          <p>{grammar.explanation_alt.value}</p>
        </div>
      {:else if grammar.explanation_vi?.value}
        <!-- Đã có lời phản hồi cho câu này thì giải thích đầy đủ thu gọn, sếp mở khi cần. Câu Coach can thiệp
             (sai lặp lại ở nhiều ngày) thì luôn mở: đó là phần giảng lại. -->
        <details class="panel explain" open={!feedback.feedbackVi || card.mode === 'intervene'}>
          <summary class="muted small">Giải thích đầy đủ</summary>
          <p>{vietSlots(grammar.explanation_vi.value)}</p>
        </details>
      {/if}
      {#if feedback.contrastNote}
        <div class="panel explain contrast-note" data-testid="contrast-note">
          <span class="muted small">Ghi chú phân biệt {name} và {contrast?.text ?? 'mẫu kia'}</span>
          <p>{feedback.contrastNote}</p>
        </div>
      {/if}
      <AiNote fields={aiFields} />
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
  .contrast-head {
    margin: 0;
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    background: var(--warn-soft);
    color: var(--warn);
    font-size: var(--fs-md);
  }
  .contrast-head strong {
    font-size: var(--fs-lg);
  }
  .after {
    display: grid;
    gap: 8px;
  }
  .line {
    display: flex;
    align-items: baseline;
    flex-wrap: wrap;
    gap: 2px 12px;
  }
  .pattern {
    font-size: var(--fs-xl);
    font-weight: 650;
  }
  .vi {
    font-weight: 600;
  }
  .explain {
    display: grid;
    gap: 6px;
    justify-items: start;
  }
  .feedback-vi {
    margin: 0;
    font-size: var(--fs-md);
  }
  .explain summary {
    cursor: pointer;
    min-height: 32px;
    display: flex;
    align-items: center;
  }
  .explain p {
    margin: 0;
    white-space: pre-wrap;
    font-size: var(--fs-sm);
  }
  .more {
    justify-self: start;
    display: inline-flex;
    align-items: center;
    min-height: 44px;
    font-weight: 600;
    text-decoration: none;
  }
</style>

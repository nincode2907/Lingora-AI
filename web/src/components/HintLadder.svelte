<script>
  /**
   * Thang gợi ý của một câu (chọn nghĩa, gõ cách đọc, bài ngữ pháp): một liên kết nhỏ «Cho sếp một
   * gợi ý» thay vì lộ đáp án ngay. Gợi ý hiện ngay tại chỗ; mở hết thì liên kết thành «Xem đáp án»
   * (tính là «Quên»). Mở gợi ý thì thẻ quay lại sớm hơn (đúng sau gợi ý chỉ được «Khó»), có ghi nhỏ.
   * Gợi ý lấy từ dữ liệu đã lưu hoặc do code tính, không gọi AI. Phím tắt H nằm ở ExerciseCard.
   *
   * Khi đã mở ít nhất một gợi ý, có thêm dòng ScienceIndicator nhỏ “Thang gợi ý” (chưa mở gợi ý nào thì
   * không hiện: lúc đó phương pháp chưa được dùng).
   *
   * Props: ladder = { shown (các gợi ý đã mở), remaining, loading, error, locked, feedback, request,
   * reveal }.
   */
  import ScienceIndicator from './ScienceIndicator.svelte';

  let { ladder } = $props();

  const fb = $derived(ladder.feedback);
</script>

{#if fb}
  {#if fb.gaveUp}
    <p class="note small muted">Đã xem đáp án: tính là “Quên”, thẻ sẽ quay lại sớm.</p>
  {:else if fb.hintsUsed > 0}
    <p class="note small muted">
      Có dùng gợi ý nên {fb.correct ? 'thẻ tính là “Khó” và ' : 'thẻ '}sẽ quay lại sớm hơn.
    </p>
  {/if}
{:else}
  <div class="ladder">
    {#each ladder.shown as h, i (i)}
      <p class="line reveal" data-testid="hint-line"><span class="muted small">Gợi ý {i + 1}</span> {h.text}</p>
    {/each}
    <div class="ask">
      {#if ladder.remaining > 0}
        <button type="button" class="link-btn" disabled={ladder.locked || ladder.loading} onclick={ladder.request}>
          Cho sếp một gợi ý <kbd>H</kbd>
        </button>
      {:else}
        <button type="button" class="link-btn give-up" disabled={ladder.locked} onclick={ladder.reveal}>Xem đáp án</button>
      {/if}
      <span class="quiet faint small">
        {ladder.remaining > 0 ? 'Dùng gợi ý thì thẻ sẽ quay lại sớm hơn.' : 'Xem đáp án tính là “Quên”.'}
      </span>
    </div>
    {#if ladder.error}<p class="error small">{ladder.error}</p>{/if}
    {#if ladder.shown.length}
      <div class="science"><ScienceIndicator id="hint-ladder" situation="hint" /></div>
    {/if}
  </div>
{/if}

<style>
  .ladder {
    display: grid;
    gap: 6px;
  }
  .line {
    margin: 0;
    padding: 8px 12px;
    border-left: 3px solid var(--theme);
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-size: var(--fs-sm);
    line-height: 1.5;
  }
  .line .muted {
    margin-right: 6px;
    font-weight: 600;
  }
  .ask {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 12px;
  }
  /* Liên kết yên tĩnh, không phải nút lớn; vùng chạm vẫn cao 44px. */
  .link-btn {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 44px;
    padding: 0;
    border: none;
    background: none;
    color: var(--theme);
    font: inherit;
    font-size: var(--fs-sm);
    font-weight: 600;
    text-decoration: underline;
    text-underline-offset: 3px;
    cursor: pointer;
    touch-action: manipulation;
  }
  .link-btn:disabled {
    opacity: 0.5;
    cursor: default;
  }
  .link-btn.give-up {
    color: var(--muted);
  }
  kbd {
    display: none;
    padding: 0 5px;
    border: 1px solid currentColor;
    border-bottom-width: 2px;
    border-radius: 5px;
    font: inherit;
    font-size: var(--fs-xs);
    line-height: 1.4;
    opacity: 0.6;
  }
  @media (hover: hover) and (pointer: fine) {
    kbd {
      display: inline-block;
    }
  }
  /* Chừa chỗ để vùng chạm của dòng khoa học không đè lên nút gợi ý phía trên. */
  .science {
    margin-top: 6px;
  }
  .note {
    margin: 0;
  }
  .error {
    margin: 0;
  }
</style>

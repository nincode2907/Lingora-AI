<script>
  /**
   * Nút «Tính là đúng» sau một câu bị chấm sai oan: máy chủ ghi thêm bản sửa (lượt gốc giữ nguyên),
   * lịch ôn xếp như đã trả lời «Được». Dùng trong lượt ôn (ExerciseCard) và ở trang mẫu (GrammarItem).
   *
   * Props: fb (kết quả: { correct, overridden, saved, logId, overrideError }), busy, canSave (điền
   * chỗ trống và sắp xếp câu mới lưu được câu trả lời thành đáp án hợp lệ), oncount(saveAnswer),
   * latest (false khi thẻ đã có lượt trả lời mới hơn: máy chủ chỉ cho sửa lượt mới nhất của thẻ).
   */
  let { fb, busy = false, canSave = false, latest = true, oncount } = $props();

  const wrong = $derived(!!fb && !fb.correct && !fb.overridden && fb.logId != null);
  const canOverride = $derived(wrong && latest);
  const expired = $derived(wrong && !latest);
</script>

{#if fb && (canOverride || expired || fb.overridden || fb.overrideError)}
  <div class="override reveal">
    {#if fb.overridden}
      <p class="muted small">
        Đã tính là đúng: lịch ôn xếp như khi trả lời «{fb.hintsUsed > 0 ? 'Khó' : 'Được'}»{fb.hintsUsed > 0 ? ' (đã dùng gợi ý)' : ''}.{#if fb.saved} Câu trả lời này sẽ được nhận là đúng từ lần sau.{/if}
      </p>
    {:else if canOverride}
      <span class="ask small muted">Chấm sai oan?</span>
      <button class="btn sm soft" disabled={busy} onclick={() => oncount(false)}>
        <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M3.5 8.5l3 3 6-7" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" /></svg>
        Tính là đúng
      </button>
      {#if canSave}
        <button class="btn sm" disabled={busy} onclick={() => oncount(true)}>Tính là đúng và nhớ câu này</button>
      {/if}
    {:else if expired}
      <p class="muted small">Chỉ sửa được lượt trả lời mới nhất của thẻ; câu này đã có lượt sau nên hết quyền «Tính là đúng».</p>
    {/if}
    {#if fb.overrideError}<p class="error small">{fb.overrideError}</p>{/if}
  </div>
{/if}

<style>
  .override {
    margin-top: 12px;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .override p {
    margin: 0;
  }
</style>

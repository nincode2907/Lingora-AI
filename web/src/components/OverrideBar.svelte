<script>
  /**
   * Nút «Tính là đúng» sau một câu bị chấm sai oan: máy chủ ghi thêm bản sửa (lượt gốc giữ nguyên),
   * lịch ôn xếp như đã trả lời «Được». Dùng trong lượt ôn (ExerciseCard) và ở trang mẫu (GrammarItem).
   *
   * Props: fb (kết quả: { correct, overridden, saved, logId, overrideError }), busy, canSave (điền
   * chỗ trống và sắp xếp câu mới lưu được câu trả lời thành đáp án hợp lệ), oncount(saveAnswer).
   */
  let { fb, busy = false, canSave = false, oncount } = $props();

  const canOverride = $derived(!!fb && !fb.correct && !fb.overridden && fb.logId != null);
</script>

{#if fb && (canOverride || fb.overridden || fb.overrideError)}
  <div class="override">
    {#if fb.overridden}
      <p class="muted small">
        Đã tính là đúng: lịch ôn xếp như khi trả lời «Được».{#if fb.saved} Câu trả lời này sẽ được nhận là đúng từ lần sau.{/if}
      </p>
    {:else if canOverride}
      <button class="btn" disabled={busy} onclick={() => oncount(false)}>Tính là đúng</button>
      {#if canSave}
        <button class="btn" disabled={busy} onclick={() => oncount(true)}>Tính là đúng và nhớ câu này</button>
      {/if}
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

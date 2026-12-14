<script>
  /**
   * Đánh giá tự động sau câu máy chấm đúng (nhanxet 14/12/2026, mục 3.2): không hỏi 4 mức sau mỗi câu,
   * chỉ cho sếp chủ động hạ kết quả khi biết mình vừa đoán. «Em đoán thôi» ghi bản sửa «Quên» (lượt
   * gốc giữ nguyên), thẻ quay lại sớm.
   *
   * Props: fb (kết quả câu vừa chấm), busy, onguess().
   */
  import { canMarkGuessed } from '../review-session.js';

  let { fb, busy = false, onguess } = $props();

  const can = $derived(canMarkGuessed(fb));
  const label = $derived(fb?.rating === 'hard' ? 'Nhớ được, còn chật vật' : 'Nhớ được');
</script>

{#if fb && (can || fb.guessed || fb.guessError)}
  <div class="guess reveal">
    {#if fb.guessed}
      <p class="muted small">Đã ghi là đoán: lịch ôn xếp như “Quên”, thẻ sẽ quay lại sớm và chưa tính là nhớ.</p>
    {:else}
      <span class="small muted">Đánh giá tự động: <strong>{label}</strong></span>
      <button class="btn sm soft" disabled={busy} onclick={onguess}>Em đoán thôi</button>
    {/if}
    {#if fb.guessError}<p class="error small">{fb.guessError}</p>{/if}
  </div>
{/if}

<style>
  .guess {
    margin-top: 12px;
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: center;
  }
  .guess p {
    margin: 0;
  }
</style>

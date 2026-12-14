<script>
  /**
   * «Bài này có vấn đề?» sau một câu ngữ pháp (nhanxet 14/12/2026 vòng sau, mục 5): bài AI soạn có
   * thể sai đề (ví dụ は và が đều đúng mà đề chỉ nhận một). Sếp báo thì máy chủ gỡ bài, loại lượt vừa
   * rồi khỏi đánh giá, xếp lại lịch ôn từ các lượt hợp lệ; thời gian đã học vẫn tính.
   *
   * Props: fb (kết quả câu vừa chấm), busy, onreport(reason).
   */
  import { canReportExercise } from '../review-session.js';
  import { reportSummary, reasonError, MAX_REPORT_REASON } from '../exercise-report.js';

  let { fb, busy = false, onreport } = $props();

  let open = $state(false);
  let reason = $state('');
  const can = $derived(canReportExercise(fb));
  const summary = $derived(reportSummary(fb?.reportResult));
  const invalid = $derived(reasonError(reason));
</script>

{#if fb && (can || fb.reported || fb.reportError)}
  <div class="report reveal">
    {#if fb.reported}
      <div class="done" role="status">
        <p class="small"><strong>Lingora Coach:</strong> {summary.title}</p>
        <ul class="small muted">
          {#each summary.lines as line (line)}<li>{line}</li>{/each}
        </ul>
      </div>
    {:else if !open}
      <button class="link small" disabled={busy} onclick={() => (open = true)}>Bài này có vấn đề?</button>
    {:else}
      <div class="form">
        <p class="small muted">
          Ví dụ: hai đáp án đều đúng, câu “sai” thật ra vẫn đúng, đề thiếu ngữ cảnh. Em sẽ gỡ bài này và không tính câu
          vừa rồi vào đánh giá.
        </p>
        <label class="small" for="report-reason">Vì sao? (không bắt buộc)</label>
        <textarea id="report-reason" rows="2" maxlength={MAX_REPORT_REASON} bind:value={reason} placeholder="は cũng đúng ở câu này"></textarea>
        {#if invalid}<p class="error small">{invalid}</p>{/if}
        <div class="row">
          <button class="btn sm" disabled={busy || !!invalid} onclick={() => onreport(reason)}>Gỡ bài này</button>
          <button class="btn sm soft" disabled={busy} onclick={() => (open = false)}>Thôi</button>
        </div>
      </div>
    {/if}
    {#if fb.reportError}<p class="error small">{fb.reportError}</p>{/if}
  </div>
{/if}

<style>
  .report {
    margin-top: 10px;
  }
  .link {
    background: none;
    border: 0;
    padding: 4px 0;
    color: var(--muted);
    text-decoration: underline;
    cursor: pointer;
    font: inherit;
  }
  .form {
    display: grid;
    gap: 6px;
  }
  .form p,
  .done p {
    margin: 0;
  }
  textarea {
    width: 100%;
    box-sizing: border-box;
    font: inherit;
    padding: 8px;
    border-radius: 8px;
    border: 1px solid var(--line-strong);
    background: var(--card);
    color: inherit;
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .done ul {
    margin: 4px 0 0;
    padding-left: 18px;
  }
</style>

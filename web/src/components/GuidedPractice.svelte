<script>
  /**
   * C4 · Luyện có hướng dẫn: bài do máy chủ dựng từ kế hoạch dạy của Unit, chạy ngay sau trang giới
   * thiệu. Điểm giảng và câu ví dụ hiện sẵn ở trên (có hướng dẫn). Kết quả không tính vào lịch ôn; câu
   * hỏi thường của thẻ sau đó là bước tự làm.
   *
   * Props: guided ({ ex, index, total, feedback, error } từ `session.guidedView`), busy, onanswer,
   * onnext, onskip.
   */
  import ExerciseBody from './ExerciseBody.svelte';
  import { guidedLabel } from '../lesson-intro.js';

  let { guided, busy = false, onanswer, onnext, onskip } = $props();

  const ex = $derived(guided.ex);
  const help = $derived(ex.help ?? {});
  const last = $derived(guided.index + 1 >= guided.total);
</script>

{#key `${ex.plan_id}:${ex.step}`}
  <article class="card raised guided reveal" data-testid="guided-practice" aria-label="Luyện có hướng dẫn">
    <div class="top">
      <span class="mode-pill">{guidedLabel(ex)}</span>
      <span class="muted small">{guided.index + 1}/{guided.total}</span>
    </div>

    {#if help.text || help.anchor_ja || help.anchor_vi}
      <section class="panel" aria-label="Hướng dẫn">
        {#if help.title}<p class="eyebrow">{help.title}</p>{/if}
        {#if help.text}<p class="point">{help.text}</p>{/if}
        {#if help.anchor_ja}
          <div class="anchor">
            <p class="ja sentence">{help.anchor_ja}</p>
            {#if help.anchor_vi}<p class="small muted">{help.anchor_vi}</p>{/if}
          </div>
        {:else if help.anchor_vi}
          <!-- Bài khoét chính câu ví dụ: chỉ hiện nghĩa (hiện cả câu là lộ đáp án). -->
          <p class="small anchor-vi"><span class="muted">Câu cần điền nghĩa là:</span> {help.anchor_vi}</p>
        {/if}
      </section>
    {/if}

    <ExerciseBody data={ex.data} feedback={guided.feedback} {busy} hotkeys onanswer={(r) => onanswer(r)} />

    {#if guided.feedback?.feedback_vi}
      <p class="small explain">{guided.feedback.feedback_vi}</p>
    {/if}
    {#if guided.error}
      <p class="error small" role="alert">{guided.error}</p>
    {/if}

    <div class="actions">
      {#if guided.feedback || guided.error}
        <button class="btn primary lg block" type="button" onclick={onnext} data-testid="guided-next">
          {last ? 'Tiếp tục, tự làm' : 'Bài kế'}
        </button>
      {/if}
      <button class="btn link" type="button" onclick={onskip}>Bỏ luyện, kiểm tra luôn</button>
      <p class="muted small note">Phần luyện này không tính vào lịch ôn.</p>
    </div>
  </article>
{/key}

<style>
  .guided {
    display: grid;
    gap: 14px;
  }
  .top {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .mode-pill {
    display: inline-flex;
    align-items: center;
    min-height: 26px;
    padding: 0 10px;
    border-radius: 999px;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-size: var(--fs-xs);
    font-weight: 650;
  }
  .panel {
    display: grid;
    gap: 6px;
    padding: 12px 14px;
    border-radius: var(--radius);
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .eyebrow,
  .point,
  .anchor p {
    margin: 0;
  }
  .point {
    line-height: 1.55;
  }
  .anchor-vi {
    margin: 0;
    padding-top: 4px;
  }
  .anchor {
    display: grid;
    gap: 2px;
    padding-top: 4px;
  }
  .sentence {
    font-size: var(--fs-lg);
    line-height: 1.8;
  }
  .explain {
    margin: 0;
    line-height: 1.55;
  }
  .actions {
    display: grid;
    gap: 4px;
    justify-items: center;
  }
  .note {
    margin: 0;
  }
</style>

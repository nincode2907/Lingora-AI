<script>
  /**
   * Câu dò cho mục «đã biết» (Mốc 5): một câu chọn đáp án xen vào buổi học. Trả lời sai thì mục đó
   * quay lại lịch học (máy chủ làm), ở đây chỉ hỏi và báo kết quả.
   * `probeSession` là ProbeSession (probe-session.js); `ondone` gọi khi sếp bấm «Tiếp tục».
   */
  let { probeSession, ondone } = $props();

  let busy = $state(false);
  let error = $state('');
  let result = $state(null);

  const q = $derived(probeSession.probe?.question);

  async function pick(choice) {
    busy = true;
    error = '';
    const ok = await probeSession.answer(choice);
    busy = false;
    if (ok) result = probeSession.result;
    else error = probeSession.error;
  }

  function skip() {
    probeSession.dismiss();
    ondone?.();
  }
</script>

{#if q}
  <section class="card probe" aria-live="polite">
    <p class="muted small">Câu dò nhanh · mục bạn đã đánh dấu «đã biết»</p>
    <p class="prompt ja">{q.prompt}</p>
    {#if q.reading}<p class="muted ja">{q.reading}</p>{/if}
    <p>{q.ask}</p>
    {#if q.hint}<p class="muted small">{q.hint}</p>{/if}
    {#if error}<p class="error">{error}</p>{/if}
    {#if result}
      {#if result.already}
        <p class="muted">Câu này đã được trả lời rồi.</p>
      {:else if result.correct}
        <p class="ok">Đúng. Mục này giữ nguyên «đã biết».</p>
      {:else}
        <p class="error">Chưa đúng. Đáp án: {result.expected}. Mục này quay lại lịch học để ôn lại.</p>
      {/if}
      <button class="btn primary block" type="button" onclick={() => ondone?.()}>Tiếp tục</button>
    {:else}
      <div class="options">
        {#each q.options as o (o)}
          <button class="btn block" type="button" disabled={busy} onclick={() => pick(o)}>{o}</button>
        {/each}
        <button class="btn link" type="button" disabled={busy} onclick={() => pick(null)}>Không biết</button>
      </div>
      <button class="btn link" type="button" disabled={busy} onclick={skip}>Bỏ qua câu này</button>
    {/if}
  </section>
{/if}

<style>
  .probe {
    display: grid;
    gap: 8px;
  }
  .prompt {
    font-size: 1.6rem;
    margin: 0;
    text-align: center;
  }
  .options {
    display: grid;
    gap: 8px;
  }
  .ok {
    color: var(--theme);
    font-weight: 600;
  }
</style>

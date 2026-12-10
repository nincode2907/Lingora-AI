<script>
  /**
   * Câu dò cho mục «đã biết» (Mốc 5): một câu chọn đáp án xen vào buổi học. Trả lời sai thì mục đó
   * quay lại lịch học (máy chủ làm), ở đây chỉ hỏi và báo kết quả.
   * `probeSession` là ProbeSession (probe-session.js); `ondone` gọi khi sếp bấm «Tiếp tục».
   */
  import AnswerOption from './AnswerOption.svelte';
  import ResultBanner from './ResultBanner.svelte';

  let { probeSession, ondone } = $props();

  let busy = $state(false);
  let error = $state('');
  let result = $state(null);
  // Phương án vừa chọn, để tô đúng/sai sau khi chấm.
  let given = $state(null);

  const q = $derived(probeSession.probe?.question);

  async function pick(choice) {
    busy = true;
    error = '';
    given = choice;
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
  <section class="card raised probe" aria-live="polite">
    <div class="meta">
      <span class="badge">Câu dò nhanh</span>
      <span class="muted small">mục sếp đã đánh dấu «đã biết»</span>
    </div>
    <div class="ask">
      <p class="prompt ja">{q.prompt}</p>
      {#if q.reading}<p class="reading muted ja">{q.reading}</p>{/if}
      <p class="q">{q.ask}</p>
      {#if q.hint}<p class="muted small">{q.hint}</p>{/if}
    </div>
    {#if error}<p class="error">{error}</p>{/if}
    {#if result}
      <div class="options">
        {#each q.options as o (o)}
          <AnswerOption
            right={!result.already && o === result.expected}
            wrong={!result.already && !result.correct && given === o}
            dim={o !== result.expected && given !== o}
            disabled
          >
            {o}
          </AnswerOption>
        {/each}
      </div>
      {#if result.already}
        <p class="muted">Câu này đã được trả lời rồi.</p>
      {:else if result.correct}
        <ResultBanner ok title="Đúng rồi.">Mục này giữ nguyên «đã biết».</ResultBanner>
      {:else}
        <!-- Phương án đúng đã được tô ✓ nên chỉ một dòng, không nhắc lại đáp án. -->
        <ResultBanner title="Chưa đúng." />
        <p class="muted small">Mục này quay lại lịch học để ôn lại.</p>
      {/if}
      <button class="btn primary lg block" type="button" onclick={() => ondone?.()}>Tiếp tục</button>
    {:else}
      <div class="options">
        {#each q.options as o (o)}
          <AnswerOption disabled={busy} onclick={() => pick(o)}>{o}</AnswerOption>
        {/each}
      </div>
      <div class="secondary">
        <button class="btn sm sec" type="button" disabled={busy} onclick={() => pick(null)}>Không biết</button>
        <button class="btn sm sec" type="button" disabled={busy} onclick={skip}>Bỏ qua câu này</button>
      </div>
    {/if}
  </section>
{/if}

<style>
  .probe {
    display: grid;
    gap: 14px;
    animation: lg-rise var(--dur) var(--ease-out) backwards;
  }
  .meta {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 8px;
  }
  .ask {
    display: grid;
    justify-items: center;
    gap: 2px;
    text-align: center;
  }
  .ask p {
    margin: 0;
  }
  .prompt {
    font-size: clamp(2rem, 9vw, 3rem);
    line-height: 1.2;
    font-weight: 600;
  }
  .ask .q {
    margin-top: 8px;
    font-weight: 600;
  }
  .options {
    display: grid;
    gap: 8px;
  }
  .probe > p {
    margin: 0;
  }
  .secondary {
    display: flex;
    gap: 8px;
  }
  .btn.sec {
    flex: 1;
    background: transparent;
    border-color: var(--line);
    color: var(--muted);
    font-weight: 500;
  }
</style>

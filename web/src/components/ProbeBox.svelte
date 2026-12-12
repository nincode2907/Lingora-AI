<script>
  /**
   * Câu dò cho mục «đã biết» (Mốc 5): một câu chọn đáp án xen vào buổi học. Trả lời sai thì mục đó
   * quay lại lịch học (máy chủ làm), ở đây chỉ hỏi và báo kết quả.
   * Câu thăm dò của Knowledge Radar (`purpose = 'explore'`): hỏi phần chưa học cùng nhau; sai không
   * tính là lỗi, đúng đủ số lần cách nhau thật thì máy chủ xác nhận mục đã biết (`radar_confirmed`).
   * `probeSession` là ProbeSession (probe-session.js); `ondone` gọi khi sếp bấm «Tiếp tục».
   */
  import { plainQuotes } from '../text-decode.js';
  import AnswerOption from './AnswerOption.svelte';
  import ResultBanner from './ResultBanner.svelte';
  import { answerKeyAction, hotkeyLabel } from '../answer-keys.js';
  import { markChoices } from '../choice-mark.js';

  let { probeSession, ondone } = $props();

  let busy = $state(false);
  let error = $state('');
  let result = $state(null);
  // Phương án vừa chọn, để tô đúng/sai sau khi chấm.
  let given = $state(null);

  const q = $derived(probeSession.probe?.question);
  const explore = $derived(probeSession.probe?.purpose === 'explore');
  // Tô đúng/sai: câu đã trả lời từ trước (`already`) thì không tô.
  const marked = $derived(
    result && !result.already
      ? markChoices(q?.options, { correct: result.correct, expected: result.expected, expectedList: result.expected_list, given })
      : { marks: [], missing: '' },
  );

  // Phím 1–9 chọn phương án, 0 là «Không biết»; có kết quả thì Enter / Space để tiếp tục.
  function onKey(e) {
    if (!q) return;
    const act = answerKeyAction(e, {
      count: q.options.length,
      answered: !!result,
      busy,
      zero: true,
      blocked: !!document.getElementById('more-sheet'),
    });
    if (!act) return;
    e.preventDefault();
    if (act.type === 'choose') pick(q.options[act.index]);
    else if (act.type === 'unknown') pick(null);
    else ondone?.();
  }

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

<svelte:window onkeydown={onKey} />

{#if q}
  <section class="card raised probe" aria-live="polite">
    <div class="meta">
      {#if explore}
        <span class="badge">Câu thăm dò</span>
        <span class="muted small">Phần mình chưa học cùng nhau, chưa biết cũng không sao.</span>
      {:else}
        <span class="badge">Câu dò nhanh</span>
        <span class="muted small">mục sếp đã đánh dấu “đã biết”</span>
      {/if}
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
        {#each q.options as o, i (o)}
          <AnswerOption
            right={marked.marks[i] === 'right'}
            wrong={marked.marks[i] === 'wrong'}
            dim={result.already ? o !== result.expected && given !== o : marked.marks[i] === 'dim'}
            disabled
          >
            {plainQuotes(o)}
          </AnswerOption>
        {/each}
      </div>
      {#if result.already}
        <p class="muted">Câu này đã được trả lời rồi.</p>
      {:else if result.correct && explore}
        <ResultBanner ok title="Đúng rồi.">
          {#if result.radar_confirmed}
            Sếp đúng mục này đủ số lần, cách nhau ít nhất 8 giờ: em ghi nhận sếp đã biết và bỏ phần học mới của nó.
          {:else}
            Em sẽ hỏi lại ở một buổi khác để chắc chắn không phải đoán trúng.
          {/if}
        </ResultBanner>
      {:else if result.correct}
        <ResultBanner ok title="Đúng rồi.">Mục này giữ nguyên “đã biết”.</ResultBanner>
      {:else if explore}
        <ResultBanner title="Mục này mình chưa học.">{#if marked.missing}Đáp án: {marked.missing}{/if}</ResultBanner>
        <p class="muted small">Không tính là lỗi và không đổi lịch học.</p>
      {:else}
        <!-- Phương án đúng đã được tô ✓ nên chỉ một dòng; không phương án nào khớp thì nhắc đáp án. -->
        {#if marked.missing}
          <ResultBanner title="Chưa đúng. Đáp án:">{marked.missing}</ResultBanner>
        {:else}
          <ResultBanner title="Chưa đúng." />
        {/if}
        <p class="muted small">Mục này quay lại lịch học để ôn lại.</p>
      {/if}
      <button class="btn primary lg block" type="button" onclick={() => ondone?.()}>Tiếp tục <kbd class="onprimary">Enter</kbd></button>
    {:else}
      <div class="options">
        {#each q.options as o, i (o)}
          <AnswerOption disabled={busy} hotkey={hotkeyLabel(i)} onclick={() => pick(o)}>{plainQuotes(o)}</AnswerOption>
        {/each}
      </div>
      <div class="secondary">
        <button class="btn sm sec" type="button" disabled={busy} onclick={() => pick(null)}>Không biết <kbd>0</kbd></button>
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
  /* Gợi ý phím tắt: chỉ hiện trên máy có chuột và bàn phím. */
  kbd {
    display: none;
    min-width: 1.7em;
    margin-left: 4px;
    padding: 0 6px;
    border: 1px solid currentColor;
    border-bottom-width: 2px;
    border-radius: 6px;
    font: inherit;
    font-size: var(--fs-xs);
    font-weight: 600;
    line-height: 1.5;
    text-align: center;
    opacity: 0.6;
  }
  kbd.onprimary {
    border-color: rgba(255, 255, 255, 0.55);
    opacity: 0.85;
  }
  @media (hover: hover) and (pointer: fine) and (min-width: 768px) {
    kbd {
      display: inline-block;
    }
  }
</style>

<script>
  /**
   * Phần thân của một bài ngữ pháp, tự dựng theo dạng máy chủ gửi (`data.type`): chọn đáp án, điền
   * chỗ trống, sắp xếp câu, ghép cặp. Máy chủ chấm; ở đây chỉ thu câu trả lời và hiện kết quả.
   *
   * Props: data (bài đã ẩn đáp án), feedback ({ correct, expected, given } khi đã có kết quả),
   * busy, onanswer(response) với response là `{ choice }`, `{ typed }`, `{ order }` hoặc `{ pairs }`.
   * Dùng trong thẻ ôn (GrammarCard) và ở trang mẫu (thử bài, không ghi lịch).
   */
  import { untrack } from 'svelte';
  import {
    startOrdering,
    bankOf,
    sentenceOf,
    pick,
    unpick,
    reset,
    isComplete as orderComplete,
    answerOrder,
  } from '../ordering.js';
  import {
    startMatching,
    tapLeft,
    tapRight,
    leftOfRight,
    isComplete as matchComplete,
    answerPairs,
  } from '../matching.js';
  import AnswerOption from './AnswerOption.svelte';
  import ResultBanner from './ResultBanner.svelte';

  let { data, feedback = null, busy = false, onanswer } = $props();

  const BLANK = '＿＿';
  const locked = $derived(busy || !!feedback);

  let typed = $state('');
  // Mỗi bài được dựng lại bằng {#key} ở nơi dùng nên chỉ cần giá trị ban đầu.
  let ord = $state(untrack(() => startOrdering(data.pieces ?? [])));
  let mat = $state(untrack(() => startMatching(data.lefts ?? [], data.rights ?? [])));

  const stemParts = $derived(
    data.type === 'cloze' && typeof data.stem === 'string' ? data.stem.split(BLANK) : [],
  );
  const bank = $derived(bankOf(ord));
  const sentence = $derived(sentenceOf(ord));
  // Số thứ tự của cặp đã ghép (theo thứ tự vế trái), hiện ở cả hai vế để nhìn ra cặp nào đi với nhau.
  const pairNo = $derived(Object.fromEntries(mat.lefts.filter((l) => l in mat.pairs).map((l, i) => [l, i + 1])));

  function submitCloze(e) {
    e.preventDefault();
    const t = typed.trim();
    if (!t || locked) return;
    onanswer({ typed: t });
  }

  function submitOrder() {
    if (!orderComplete(ord) || locked) return;
    onanswer({ order: answerOrder(ord) });
  }

  function submitPairs() {
    if (!matchComplete(mat) || locked) return;
    onanswer({ pairs: answerPairs(mat) });
  }
</script>

<div class="body">
  {#if data.hint_vi}
    <p class="hint"><span class="muted small">Gợi ý:</span> {data.hint_vi}</p>
  {/if}

  {#if data.type === 'choice'}
    <p class="stem ja">{data.stem}</p>
    <div class="options">
      {#each data.options ?? [] as opt, i (i)}
        <AnswerOption
          ja
          right={!!feedback && opt === feedback.expected}
          wrong={!!feedback && !feedback.correct && feedback.given === opt}
          dim={!!feedback && opt !== feedback.expected && feedback.given !== opt}
          disabled={locked}
          onclick={() => onanswer({ choice: opt })}
        >
          {opt}
        </AnswerOption>
      {/each}
    </div>
  {:else if data.type === 'cloze'}
    <p class="stem ja">
      {stemParts[0]}<span class="blank" class:right={feedback?.correct} class:wrong={feedback && !feedback.correct}>{typed.trim() || BLANK}</span>{stemParts.slice(1).join(BLANK)}
    </p>
    <form onsubmit={submitCloze}>
      <input
        class="ja"
        bind:value={typed}
        lang="ja"
        autocomplete="off"
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        enterkeyhint="done"
        placeholder="Gõ phần điền vào chỗ trống"
        aria-label="Phần điền vào chỗ trống"
        disabled={locked}
        class:right={feedback?.correct}
        class:wrong={feedback && !feedback.correct}
      />
      {#if !feedback}
        <button class="btn primary lg block" type="submit" disabled={locked || !typed.trim()}>Kiểm tra</button>
      {/if}
    </form>
  {:else if data.type === 'ordering'}
    <p class="muted small">Chạm các mảnh theo đúng thứ tự để ghép thành câu.</p>
    <div
      class="sentence"
      class:right={feedback?.correct}
      class:wrong={feedback && !feedback.correct}
      aria-label="Câu đang ghép"
    >
      {#each sentence as p (p.index)}
        <button type="button" class="piece ja" disabled={locked} onclick={() => (ord = unpick(ord, p.index))}>
          {p.text}
        </button>
      {:else}
        <span class="placeholder faint small">Chạm mảnh bên dưới để đặt vào đây</span>
      {/each}
    </div>
    {#if bank.length}
      <div class="bank" aria-label="Các mảnh còn lại">
        {#each bank as p (p.index)}
          <button type="button" class="piece ja" disabled={locked} onclick={() => (ord = pick(ord, p.index))}>
            {p.text}
          </button>
        {/each}
      </div>
    {/if}
    {#if !feedback}
      <div class="row">
        <button class="btn" type="button" disabled={locked || sentence.length === 0} onclick={() => (ord = reset(ord))}>
          Xếp lại
        </button>
        <button class="btn primary" type="button" disabled={locked || !orderComplete(ord)} onclick={submitOrder}>
          Kiểm tra
        </button>
      </div>
    {/if}
  {:else if data.type === 'matching'}
    <p class="muted small">Chạm một vế bên trái, rồi vế bên phải tương ứng. Chạm lại để gỡ cặp.</p>
    <div class="pairs">
      <div class="col">
        {#each mat.lefts as l (l)}
          <button
            type="button"
            class="cell ja"
            class:selected={mat.selected === l}
            class:paired={l in mat.pairs}
            disabled={locked}
            onclick={() => (mat = tapLeft(mat, l))}
          >
            <span class="txt">{l}</span>
            {#if l in mat.pairs}<span class="no" aria-label="cặp {pairNo[l]}">{pairNo[l]}</span>{/if}
          </button>
        {/each}
      </div>
      <div class="col">
        {#each mat.rights as r (r)}
          {@const owner = leftOfRight(mat, r)}
          <button
            type="button"
            class="cell"
            class:paired={owner !== null}
            disabled={locked}
            onclick={() => (mat = tapRight(mat, r))}
          >
            <span class="txt">{r}</span>
            {#if owner !== null}<span class="no" aria-label="cặp {pairNo[owner]}">{pairNo[owner]}</span>{/if}
          </button>
        {/each}
      </div>
    </div>
    {#if !feedback}
      <button class="btn primary lg block" type="button" disabled={locked || !matchComplete(mat)} onclick={submitPairs}>
        Kiểm tra
      </button>
    {/if}
  {:else}
    <p class="muted">Dạng bài này chưa hỗ trợ trên giao diện.</p>
  {/if}

  {#if feedback}
    {#if feedback.correct}
      <ResultBanner ok title="Đúng rồi.">
        {#if feedback.overridden}<span class="small">Đã tính là đúng theo ý sếp.</span>{/if}
      </ResultBanner>
    {:else}
      <ResultBanner title="Chưa đúng">
        Đáp án: <span class="ja">{feedback.expected}</span>
      </ResultBanner>
    {/if}
  {/if}
</div>

<style>
  .body {
    display: grid;
    gap: 14px;
  }
  .hint {
    margin: 0;
  }
  .stem {
    margin: 0;
    font-size: 1.5rem;
    line-height: 1.7;
  }
  .blank {
    display: inline-block;
    min-width: 2.5em;
    padding: 0 8px;
    border-bottom: 3px solid var(--theme);
    border-radius: 6px 6px 0 0;
    background: var(--theme-soft);
    color: var(--theme);
    text-align: center;
    transition:
      background-color var(--dur-fast),
      color var(--dur-fast),
      border-color var(--dur-fast);
  }
  .blank.wrong {
    border-color: var(--danger);
    background: var(--danger-soft);
    color: var(--danger);
  }
  .options {
    display: grid;
    gap: 8px;
  }
  form {
    display: grid;
    gap: 10px;
  }
  form input {
    width: 100%;
    min-height: 56px;
    padding: 0 14px;
    font-size: 1.3rem;
    border: 2px solid var(--line-strong);
    border-radius: 14px;
    background: var(--surface-2);
    transition:
      border-color var(--dur-fast),
      background-color var(--dur-fast),
      box-shadow var(--dur-fast);
  }
  form input:focus {
    outline: none;
    border-color: var(--theme);
    background: var(--card);
    box-shadow: 0 0 0 4px color-mix(in srgb, var(--theme) 16%, transparent);
  }
  form input:disabled {
    opacity: 1;
  }
  form input.right {
    border-color: var(--theme);
    background: var(--theme-soft);
    color: var(--theme-ink);
    animation: lg-pop var(--dur-slow) var(--ease-spring);
  }
  form input.wrong {
    border-color: var(--danger);
    background: var(--danger-soft);
    color: var(--danger);
    animation: lg-shake var(--dur-slow) var(--ease);
  }

  /* Sắp xếp câu: «câu đang ghép» là vạch kẻ sáng, «kho» là khay xám hơi lõm. */
  .sentence,
  .bank {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    min-height: 60px;
    padding: 10px;
    border-radius: var(--radius-sm);
    align-items: center;
  }
  .sentence {
    background: var(--card);
    border: 2px solid var(--line-strong);
    transition:
      border-color var(--dur-fast),
      background-color var(--dur-fast);
  }
  .sentence.right {
    border-color: var(--theme);
    background: var(--theme-soft);
    animation: lg-pop var(--dur-slow) var(--ease-spring);
  }
  .sentence.wrong {
    border-color: var(--danger);
    background: var(--danger-soft);
    animation: lg-shake var(--dur-slow) var(--ease);
  }
  .bank {
    background: var(--surface-2);
    border: 1px dashed var(--line-strong);
  }
  .placeholder {
    padding: 0 4px;
  }
  .piece {
    animation: lg-scale-in var(--dur-fast) var(--ease-out) backwards;
    min-height: 44px;
    padding: 6px 14px;
    border: 1px solid var(--line-strong);
    border-bottom-width: 2px;
    border-radius: 10px;
    background: var(--card);
    color: var(--text);
    font: inherit;
    font-size: 1.2rem;
    cursor: pointer;
    touch-action: manipulation;
  }
  .piece:disabled {
    cursor: default;
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .row .btn.primary {
    flex: 1;
  }

  /* Ghép cặp: hai cột, số thứ tự nhỏ báo cặp nào đi với nhau. */
  .pairs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 10px;
  }
  .col {
    display: grid;
    gap: 8px;
    align-content: start;
  }
  .cell {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-height: 52px;
    padding: 8px 12px;
    border: 1px solid var(--line-strong);
    border-radius: 12px;
    background: var(--card);
    color: var(--text);
    font: inherit;
    text-align: left;
    cursor: pointer;
    touch-action: manipulation;
    transition:
      transform var(--dur-fast) var(--ease),
      background-color var(--dur-fast),
      border-color var(--dur-fast),
      box-shadow var(--dur) var(--ease);
  }
  .cell.ja {
    font-size: 1.2rem;
  }
  .txt {
    min-width: 0;
  }
  .no {
    flex: none;
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: var(--theme);
    color: #fff;
    font-size: var(--fs-xs);
    font-weight: 700;
    animation: lg-scale-in var(--dur-fast) var(--ease-spring) backwards;
  }
  .cell:not(:disabled):active {
    transform: scale(0.97);
  }
  @media (hover: hover) {
    .cell:not(:disabled):hover {
      border-color: var(--theme);
    }
  }
  .cell:disabled {
    cursor: default;
  }
  .cell.selected {
    border-color: var(--theme);
    box-shadow: 0 0 0 3px color-mix(in srgb, var(--theme) 22%, transparent);
  }
  .cell.paired {
    background: var(--theme-soft);
    border-color: var(--theme);
  }
</style>

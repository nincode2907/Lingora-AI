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
        <button
          type="button"
          class="btn option ja"
          class:right={feedback && opt === feedback.expected}
          class:wrong={feedback && !feedback.correct && feedback.given === opt}
          disabled={locked}
          onclick={() => onanswer({ choice: opt })}
        >
          {opt}
        </button>
      {/each}
    </div>
  {:else if data.type === 'cloze'}
    <p class="stem ja">
      {stemParts[0]}<span class="blank">{typed.trim() || BLANK}</span>{stemParts.slice(1).join(BLANK)}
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
        <button class="btn primary block" type="submit" disabled={locked || !typed.trim()}>Kiểm tra</button>
      {/if}
    </form>
  {:else if data.type === 'ordering'}
    <p class="muted small">Chạm các mảnh theo đúng thứ tự để ghép thành câu.</p>
    <div class="sentence" aria-label="Câu đang ghép">
      {#each sentence as p (p.index)}
        <button type="button" class="piece ja" disabled={locked} onclick={() => (ord = unpick(ord, p.index))}>
          {p.text}
        </button>
      {:else}
        <span class="muted small">Chưa chọn mảnh nào</span>
      {/each}
    </div>
    <div class="bank" aria-label="Các mảnh còn lại">
      {#each bank as p (p.index)}
        <button type="button" class="piece ja" disabled={locked} onclick={() => (ord = pick(ord, p.index))}>
          {p.text}
        </button>
      {/each}
    </div>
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
            {l}
          </button>
        {/each}
      </div>
      <div class="col">
        {#each mat.rights as r (r)}
          <button
            type="button"
            class="cell"
            class:paired={leftOfRight(mat, r) !== null}
            disabled={locked}
            onclick={() => (mat = tapRight(mat, r))}
          >
            {r}
          </button>
        {/each}
      </div>
    </div>
    {#if Object.keys(mat.pairs).length}
      <ul class="made small">
        {#each mat.lefts.filter((l) => l in mat.pairs) as l (l)}
          <li><span class="ja">{l}</span> → {mat.pairs[l]}</li>
        {/each}
      </ul>
    {/if}
    {#if !feedback}
      <button class="btn primary block" type="button" disabled={locked || !matchComplete(mat)} onclick={submitPairs}>
        Kiểm tra
      </button>
    {/if}
  {:else}
    <p class="muted">Dạng bài này chưa hỗ trợ trên giao diện.</p>
  {/if}

  {#if feedback}
    <p class="result" class:ok={feedback.correct} role="status">
      {#if feedback.correct}
        Đúng.{#if feedback.overridden} Đã tính là đúng theo ý sếp.{/if}
      {:else}
        Chưa đúng. Đáp án: <span class="ja">{feedback.expected}</span>
      {/if}
    </p>
  {/if}
</div>

<style>
  .body {
    display: grid;
    gap: 12px;
  }
  .hint {
    margin: 0;
  }
  .stem {
    margin: 0;
    font-size: 1.35rem;
    line-height: 1.6;
  }
  .blank {
    display: inline-block;
    min-width: 2.5em;
    padding: 0 6px;
    border-bottom: 2px solid var(--theme);
    color: var(--theme);
    text-align: center;
  }
  .options {
    display: grid;
    gap: 8px;
  }
  .option {
    justify-content: flex-start;
    text-align: left;
    font-weight: 500;
    padding: 10px 14px;
    height: auto;
  }
  .option:disabled {
    opacity: 1;
  }
  .option.right {
    border-color: var(--theme);
    background: #e7f6f1;
    animation: lg-pop var(--dur-slow) var(--ease);
  }
  .option.wrong {
    border-color: var(--danger);
    background: #fdeceb;
    animation: lg-shake var(--dur-slow) var(--ease);
  }
  form {
    display: grid;
    gap: 8px;
  }
  form input {
    min-height: 48px;
    padding: 0 14px;
    font-size: 1.2rem;
    border: 1px solid var(--line);
    border-radius: 12px;
    background: var(--card);
  }
  form input.right {
    border-color: var(--theme);
    background: #e7f6f1;
  }
  form input.wrong {
    border-color: var(--danger);
    background: #fdeceb;
    animation: lg-shake var(--dur-slow) var(--ease);
  }
  .sentence,
  .bank {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    min-height: 52px;
    padding: 8px;
    border: 1px dashed var(--line);
    border-radius: 10px;
    align-items: center;
  }
  .sentence {
    background: #fff;
    border-style: solid;
  }
  .piece {
    animation: lg-fade var(--dur-fast) var(--ease) backwards;
    min-height: 44px;
    padding: 6px 12px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--card);
    font-size: 1.15rem;
    cursor: pointer;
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
    min-height: 44px;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: 10px;
    background: var(--card);
    text-align: left;
    cursor: pointer;
    font-size: 1rem;
  }
  .cell {
    transition:
      transform var(--dur-fast) var(--ease),
      background-color var(--dur-fast),
      border-color var(--dur-fast);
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
    box-shadow: 0 0 0 2px #bfe8dc;
  }
  .cell.paired {
    background: #e7f6f1;
    border-color: var(--theme);
  }
  .made {
    margin: 0;
    padding-left: 20px;
  }
  .result {
    margin: 0;
    color: var(--danger);
    font-weight: 600;
    animation: lg-rise var(--dur) var(--ease) backwards;
  }
  .result.ok {
    color: var(--theme);
  }
</style>

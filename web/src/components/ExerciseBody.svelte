<script>
  /**
   * Phần thân của một bài ngữ pháp, tự dựng theo dạng máy chủ gửi (`data.type`): chọn đáp án, điền
   * chỗ trống, sắp xếp câu, ghép cặp, sửa câu sai, chia thể, chọn tình huống. Máy chủ chấm; ở đây chỉ
   * thu câu trả lời và hiện kết quả.
   *
   * Props: data (bài đã ẩn đáp án), feedback ({ correct, expected, given } khi đã có kết quả),
   * busy, onanswer(response) với response là `{ choice }`, `{ typed }`, `{ order }`, `{ pairs }` hoặc
   * `{ piece, typed }` (sửa câu sai: chỉ số mảnh sai và chữ sửa lại).
   * Dùng trong thẻ ôn (GrammarCard) và ở trang mẫu (thử bài, không ghi lịch).
   */
  import { plainQuotes } from '../text-decode.js';
  import { untrack } from 'svelte';
  import { deskFocus } from '../desk-focus.js';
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
  import GlossText from './GlossText.svelte';
  import ResultBanner from './ResultBanner.svelte';
  import HintLadder from './HintLadder.svelte';
  import { markChoices } from '../choice-mark.js';
  import { hotkeyLabel } from '../answer-keys.js';
  import { offTargetNote } from '../grammar-view.js';

  // `ladder`: thang gợi ý của thẻ ôn (trang mẫu không có). Gợi ý loại phương án, đặt sẵn mảnh đầu
  // câu hay ghép sẵn một cặp thì áp vào đây. `hotkeys`: hiện phím 1–4 trên phương án (thẻ ôn có phím
  // tắt; trang mẫu nhiều bài một lúc thì không).
  // `focus`: ô gõ tự nhận con trỏ trên máy tính (thẻ ôn; trang mẫu nhiều bài một lúc thì không).
  // `support`: từ hỗ trợ sếp chưa học trong đề (máy chủ đã bỏ từ đang kiểm); chú thích ngay trên chữ.
  let { data, feedback = null, busy = false, onanswer, ladder = null, hotkeys = false, support = [], focus = hotkeys } = $props();

  const BLANK = '＿＿';
  const locked = $derived(busy || !!feedback);
  // Câu đúng nhưng không dùng mẫu đang luyện: nói rõ, hẹn kiểm lại bằng câu khác.
  const offTarget = $derived(offTargetNote(feedback));

  let typed = $state('');
  // Sửa câu sai: mảnh sếp chọn là sai.
  let wrongPiece = $state(null);
  const isChoice = $derived(data.type === 'choice' || data.type === 'situation');
  // Mỗi bài được dựng lại bằng {#key} ở nơi dùng nên chỉ cần giá trị ban đầu.
  let ord = $state(untrack(() => startOrdering(data.pieces ?? [])));
  let mat = $state(untrack(() => startMatching(data.lefts ?? [], data.rights ?? [])));

  const stemParts = $derived(
    data.type === 'cloze' && typeof data.stem === 'string' ? data.stem.split(BLANK) : [],
  );
  // Đáp án ghép cặp máy chủ gửi dạng «犬 → con chó; 猫 → con mèo».
  const expectedPairs = $derived(
    String(feedback?.expected ?? '')
      .split('; ')
      .filter(Boolean),
  );
  const eliminated = $derived(new Set((ladder?.shown ?? []).map((h) => h.eliminate).filter(Boolean)));
  const marked = $derived(isChoice ? markChoices(data.options, feedback) : { marks: [], missing: '' });

  // Áp từng gợi ý mới (mỗi gợi ý một lần).
  let applied = 0;
  function applyCue(h) {
    if (h.place != null) ord = pick(reset(ord), h.place);
    if (h.pair) {
      const [l, r] = h.pair;
      const pairs = Object.fromEntries(Object.entries(mat.pairs).filter(([k, v]) => k !== l && v !== r));
      mat = { ...mat, pairs: { ...pairs, [l]: r }, selected: null };
    }
  }
  $effect(() => {
    const shown = ladder?.shown ?? [];
    untrack(() => {
      while (applied < shown.length) applyCue(shown[applied++]);
    });
  });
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

  function submitCorrection(e) {
    e.preventDefault();
    const t = typed.trim();
    if (!t || wrongPiece == null || locked) return;
    onanswer({ piece: wrongPiece, typed: t });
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
  <!-- Thẻ ôn không đưa sẵn gợi ý tiếng Việt: hiện lại sau khi trả lời (trước đó sếp phải xin ở thang gợi ý). -->
  {#if feedback?.hintVi && !data.hint_vi}
    <p class="hint"><span class="muted small">Gợi ý của bài:</span> {feedback.hintVi}</p>
  {/if}

  {#if isChoice}
    <!-- Câu đối chiếu (code dựng) và câu chọn tình huống hỏi bằng tiếng Việt: không ép phông tiếng Nhật. -->
    <p class="stem" class:ja={data.type === 'choice' && data.purpose !== 'contrast'} class:vi={data.type === 'situation'}><GlossText text={data.stem} words={support} /></p>
    <div class="options">
      {#each data.options ?? [] as opt, i (i)}
        <AnswerOption
          ja={data.type === 'choice'}
          right={marked.marks[i] === 'right'}
          wrong={marked.marks[i] === 'wrong'}
          dim={marked.marks[i] === 'dim'}
          eliminated={!feedback && eliminated.has(opt)}
          disabled={locked}
          hotkey={hotkeys && !feedback ? hotkeyLabel(i) : ''}
          onclick={() => onanswer({ choice: opt })}
        >
          {plainQuotes(opt)}
        </AnswerOption>
      {/each}
    </div>
  {:else if data.type === 'cloze'}
    <p class="stem ja">
      <GlossText text={stemParts[0]} words={support} /><span class="blank" class:right={feedback?.correct} class:wrong={feedback && !feedback.correct}>{typed.trim() || BLANK}</span><GlossText text={stemParts.slice(1).join(BLANK)} words={support} />
    </p>
    <form onsubmit={submitCloze}>
      <input
        class="ja"
        bind:value={typed}
        use:deskFocus={locked || !focus}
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
  {:else if data.type === 'conjugation'}
    <p class="conj">
      <span class="ja base">{data.stem}</span>
      <span class="arrow" aria-hidden="true">→</span>
      <span class="form">{data.form_vi}</span>
    </p>
    <form onsubmit={submitCloze}>
      <input
        class="ja"
        bind:value={typed}
        use:deskFocus={locked || !focus}
        lang="ja"
        autocomplete="off"
        autocapitalize="off"
        autocorrect="off"
        spellcheck="false"
        enterkeyhint="done"
        placeholder="Gõ dạng đã chia"
        aria-label="Dạng đã chia của {data.stem}"
        disabled={locked}
        class:right={feedback?.correct}
        class:wrong={feedback && !feedback.correct}
      />
      {#if !feedback}
        <button class="btn primary lg block" type="submit" disabled={locked || !typed.trim()}>Kiểm tra</button>
      {/if}
    </form>
  {:else if data.type === 'correction'}
    <p class="muted small">Câu dưới đây sai đúng một chỗ. Chạm mảnh sai rồi gõ cách sửa.</p>
    <div class="sentence fixed" aria-label="Câu cần sửa">
      {#each data.pieces ?? [] as p (p.index)}
        <button
          type="button"
          class="piece ja"
          class:picked={wrongPiece === p.index}
          aria-pressed={wrongPiece === p.index}
          disabled={locked}
          onclick={() => (wrongPiece = wrongPiece === p.index ? null : p.index)}
        >
          <GlossText text={p.text} words={support} />
        </button>
      {/each}
    </div>
    {#if wrongPiece != null}
      <form onsubmit={submitCorrection}>
        <input
          class="ja"
          bind:value={typed}
        use:deskFocus={locked || !focus}
          lang="ja"
          autocomplete="off"
          autocapitalize="off"
          autocorrect="off"
          spellcheck="false"
          enterkeyhint="done"
          placeholder="Sửa “{plainQuotes(data.pieces?.find((p) => p.index === wrongPiece)?.text ?? '')}” thành…"
          aria-label="Chữ sửa lại"
          disabled={locked}
          class:right={feedback?.correct}
          class:wrong={feedback && !feedback.correct}
        />
        {#if !feedback}
          <button class="btn primary lg block" type="submit" disabled={locked || !typed.trim()}>Kiểm tra</button>
        {/if}
      </form>
    {/if}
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
          <GlossText text={p.text} words={support} />
        </button>
      {:else}
        <span class="placeholder faint small">Chạm mảnh bên dưới để đặt vào đây</span>
      {/each}
    </div>
    {#if bank.length}
      <div class="bank" aria-label="Các mảnh còn lại">
        {#each bank as p (p.index)}
          <button type="button" class="piece ja" disabled={locked} onclick={() => (ord = pick(ord, p.index))}>
            <GlossText text={p.text} words={support} />
          </button>
        {/each}
      </div>
    {/if}
    {#if !feedback}
      <div class="row">
        <button
          class="btn"
          type="button"
          disabled={locked || sentence.length === 0}
          onclick={() => {
            ord = reset(ord);
            // Gợi ý “đặt sẵn mảnh đầu” vẫn còn hiệu lực sau khi xếp lại.
            for (const h of ladder?.shown ?? []) if (h.place != null) ord = pick(ord, h.place);
          }}
        >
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
            <span class="txt"><GlossText text={l} words={support} /></span>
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
            <span class="txt">{plainQuotes(r)}</span>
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

  {#if ladder}<HintLadder {ladder} />{/if}

  <!-- Một dòng kết quả. Chọn đáp án: phương án đã có ✓ / ✕ nên không nhắc lại. Điền, sắp xếp, ghép
       cặp không có phương án để tô nên đáp án đúng hiện rõ đúng một lần khi sai. -->
  {#if feedback}
    {#if feedback.correct && offTarget}
      <ResultBanner ok title={offTarget.title}>{offTarget.text}</ResultBanner>
    {:else if feedback.correct}
      <ResultBanner ok title={feedback.overridden ? 'Đã tính là đúng theo ý sếp.' : 'Đúng rồi.'} />
    {:else if isChoice && marked.missing}
      <ResultBanner title={feedback.gaveUp ? 'Đáp án đã hiện:' : 'Chưa đúng. Đáp án:'}>
        <span class:ja={data.type === 'choice'}>{marked.missing}</span>
      </ResultBanner>
    {:else if feedback.gaveUp && isChoice}
      <ResultBanner title="Đáp án đã hiện." />
    {:else if isChoice}
      <ResultBanner title="Chưa đúng." />
    {:else if data.type === 'matching'}
      <ResultBanner title={feedback.gaveUp ? 'Đáp án đã hiện. Các cặp đúng:' : 'Chưa đúng. Các cặp đúng:'}>
        <ul class="pairs-answer">
          {#each expectedPairs as line, i (i)}<li class="ja">{line}</li>{/each}
        </ul>
      </ResultBanner>
    {:else}
      <ResultBanner
        title={feedback.gaveUp
          ? data.type === 'ordering' || data.type === 'correction' ? 'Đáp án đã hiện. Câu đúng:' : 'Đáp án đã hiện:'
          : data.type === 'ordering' || data.type === 'correction' ? 'Chưa đúng. Câu đúng:' : 'Chưa đúng. Đáp án:'}
      >
        <span class="ja">{feedback.expected}</span>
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
  .pairs-answer {
    margin: 2px 0 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: 2px;
    font-size: var(--fs-lg);
  }
  .stem {
    margin: 0;
    font-size: 1.5rem;
    line-height: 1.7;
  }
  .stem.vi {
    font-size: var(--fs-lg);
    line-height: 1.5;
    font-weight: 600;
  }
  .conj {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 6px 12px;
    margin: 0;
  }
  .conj .base {
    font-size: 1.6rem;
    font-weight: 650;
  }
  .conj .arrow {
    color: var(--muted);
  }
  .conj .form {
    padding: 2px 10px;
    border-radius: 999px;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-weight: 600;
  }
  .piece.picked {
    border-color: var(--danger);
    background: var(--danger-soft);
    color: var(--danger);
    text-decoration: line-through;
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

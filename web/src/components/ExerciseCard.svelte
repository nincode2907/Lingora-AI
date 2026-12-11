<script>
  /**
   * Câu đang hiện của một lượt ôn hoặc buổi 5 phút: dựng đúng component theo dạng bài máy chủ chọn
   * (thẻ lật, chọn nghĩa, gõ cách đọc; thẻ ngữ pháp: chọn đáp án, điền chỗ trống, sắp xếp câu,
   * ghép cặp) kèm các nút trả lời. `view` là bản chụp trạng thái của
   * ReviewSession, `session` là chính phiên đó.
   */
  import { cubicOut } from 'svelte/easing';
  import { exerciseType, hintStepsOf } from '../review-session.js';
  import { intervalLabels } from '../interval-format.js';
  import { answerKeyAction, choiceOptionsOf, eliminatedIndexes } from '../answer-keys.js';
  import FlipCard from './FlipCard.svelte';
  import ChoiceCard from './ChoiceCard.svelte';
  import KanaInput from './KanaInput.svelte';
  import GrammarCard from './GrammarCard.svelte';
  import EditableField from './EditableField.svelte';
  import OverrideBar from './OverrideBar.svelte';

  let { view, session, allowItemActions = true } = $props();

  // Màu theo ý nghĩa: quên = đỏ, khó = vàng, được = màu chủ đạo (đặc), dễ = màu chủ đạo (nhạt).
  const GRADES = [
    { rating: 'again', label: 'Quên', key: '1' },
    { rating: 'hard', label: 'Khó', key: '2' },
    { rating: 'good', label: 'Được', key: '3' },
    { rating: 'easy', label: 'Dễ', key: '4' },
  ];

  // Máy bật «giảm chuyển động» thì thẻ đổi tức thì (CSS đã tự tắt; hiệu ứng JS phải tự kiểm).
  const reduced = () => typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;

  // Thẻ mới trượt vào từ bên phải; thẻ cũ rời sang trái, xếp chồng đúng chỗ cũ (position: absolute)
  // để bố cục không giật và không bao giờ có hai thẻ xếp dọc. Phím tắt không chờ hiệu ứng.
  function enter(node) {
    return {
      duration: reduced() ? 0 : 320,
      easing: cubicOut,
      css: (t, u) => `opacity: ${Math.min(1, t * 1.6)}; transform: translateX(${u * 36}px);`,
    };
  }
  function leave(node) {
    return {
      duration: reduced() ? 0 : 180,
      easing: cubicOut,
      css: (t, u) =>
        `position: absolute; left: 0; right: 0; top: 0; pointer-events: none; opacity: ${t}; transform: translateX(${u * -36}px);`,
    };
  }

  const card = $derived(view.current);
  const type = $derived(exerciseType(card));
  const isKanji = $derived(card?.skill === 'kanji');
  const isGrammar = $derived(!!card?.grammar);
  // Chỉ «điền chỗ trống» và «sắp xếp câu» lưu được câu trả lời thành đáp án hợp lệ.
  const canSave = $derived(type === 'cloze' || type === 'ordering');
  const fb = $derived(view.feedback);
  // Thang gợi ý của câu (thẻ lật không có): gợi ý đã mở, còn bao nhiêu, và hai thao tác.
  const hintsShown = $derived(view.hints?.shown ?? []);
  const ladder = $derived(
    type === 'flip'
      ? null
      : {
          shown: hintsShown,
          remaining: Math.max(0, hintStepsOf(card) - hintsShown.length),
          loading: !!view.hints?.loading,
          error: view.hints?.error ?? '',
          locked: view.busy || !!fb,
          feedback: fb,
          request: () => session.requestHint(),
          reveal: () => session.revealAnswer(),
        },
  );
  // Câu chọn đáp án: phím 1–9 chọn phương án theo thứ tự (bỏ qua phương án đã bị gợi ý loại).
  const choiceOptions = $derived(choiceOptionsOf(card));
  const eliminatedIdx = $derived(eliminatedIndexes(choiceOptions, hintsShown));
  // Khoảng chờ kế tiếp của từng nút (máy chủ tính sẵn trong hàng đợi); máy chủ cũ không có thì để trống.
  const ivs = $derived(intervalLabels(card));

  // Câu trả lời của bài ngữ pháp → hàm tương ứng của phiên ôn.
  function answerGrammar(r) {
    if ('choice' in r) session.choose(r.choice);
    else if ('typed' in r) session.fill(r.typed);
    else if ('order' in r) session.arrange(r.order);
    else if ('pairs' in r) session.match(r.pairs);
  }

  function setItem(kind) {
    if (!card || view.busy) return;
    const name = card.word?.written ?? card.kanji?.literal ?? card.grammar?.pattern ?? '';
    const what = isKanji ? 'chữ' : isGrammar ? 'mẫu' : 'từ';
    if (kind === 'drop' && !confirm(`Bỏ ${what} “${name}”? Mục này sẽ không hiện lại.`)) return;
    session.setItem(kind);
  }

  function onKey(e) {
    // Alt+H xin gợi ý kể cả khi đang gõ trong ô nhập (chữ h gõ vào ô là của bàn phím kana).
    if (card && !view.busy && !view.feedback && type !== 'flip' && e.code === 'KeyH' && e.altKey && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      session.requestHint();
      return;
    }
    if (!card || view.busy || e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
    // H: gợi ý kế tiếp (chỉ khi không đang gõ).
    if (!view.feedback && type !== 'flip' && (e.key === 'h' || e.key === 'H') && !e.altKey && !e.ctrlKey && !e.metaKey) {
      e.preventDefault();
      session.requestHint();
      return;
    }
    // Focus đang ở thanh điều hướng, hoặc bảng «Thêm» đang mở: phím thuộc về điều hướng, không chấm hay lật thẻ.
    if (e.target.closest?.('nav') || document.getElementById('more-sheet')) return;
    // Liên kết đang focus (như «Thoát») tự xử lý Enter và phím cách.
    if (e.target.closest?.('a[href]') && (e.key === 'Enter' || e.key === ' ')) return;
    // Câu do máy chủ chấm: phím 1–9 chọn phương án (câu chọn đáp án), Enter / Space sang câu khi đã có
    // kết quả (nút đang focus như «Sửa» tự xử lý hai phím này).
    if (type !== 'flip') {
      const act = answerKeyAction(e, {
        count: choiceOptions.length,
        answered: !!view.feedback,
        busy: view.busy,
        eliminated: eliminatedIdx,
      });
      if (act?.type === 'choose') {
        e.preventDefault();
        session.choose(choiceOptions[act.index]);
      } else if (act?.type === 'next') {
        e.preventDefault();
        session.next();
      }
      return;
    }
    if (!view.flipped && (e.key === ' ' || e.key === 'Enter')) {
      e.preventDefault();
      session.flip();
      return;
    }
    const g = view.flipped && GRADES.find((x) => x.key === e.key);
    if (g) session.grade(g.rating);
  }
</script>

<svelte:window onkeydown={onKey} />

{#if card}
  <div class="stage">
    {#key card.card_id}
      <div class="item" in:enter|global out:leave>
        <div class="main" class:isflip={type === 'flip'}>
        {#if isGrammar && type !== 'flip'}
          <GrammarCard {card} feedback={view.feedback} busy={view.busy} onanswer={answerGrammar} {ladder} hotkeys />
        {:else if type === 'choice'}
          <ChoiceCard {card} feedback={view.feedback} busy={view.busy} onchoose={(o) => session.choose(o)} {ladder} />
        {:else if type === 'kana_input'}
          <KanaInput {card} feedback={view.feedback} busy={view.busy} onsubmit={(t) => session.type(t)} {ladder} />
        {:else}
          <FlipCard
            {card}
            flipped={view.flipped}
            onflip={() => session.flip()}
            onmeaningsaved={(v, id) => session.updateMeaning(id, v)}
          />
        {/if}

        <!-- Sau khi trả lời, nghĩa sai thì sửa ngay tại đây (trước đó đáp án vẫn được giữ kín). -->
        {#if type !== 'flip' && view.feedback && card.word}
          <details class="edit-meaning reveal">
            <summary>Sửa nghĩa của từ này</summary>
            <EditableField
              itemId={card.word.id}
              field="meanings_vi"
              label="Nghĩa tiếng Việt"
              list
              value={card.word.meanings_vi?.value ?? []}
              origin={card.word.meanings_vi?.origin ?? ''}
              placeholder="Chưa có"
              onsaved={(v, id) => session.updateMeaning(id, v)}
            />
          </details>
        {/if}

        <!-- Chấm sai oan thì sửa ngay: ghi thêm bản sửa (lượt gốc giữ nguyên), lịch ôn xếp như đã trả lời «Được». -->
        <OverrideBar fb={fb?.gaveUp ? null : fb} busy={view.busy} {canSave} oncount={(save) => session.countCorrect(save)} />

        <!-- Nút chính (Lật thẻ, 4 nút chấm, Tiếp) và hàng «Đã biết / Bỏ từ này» chung một vùng dính
             đáy màn hình, nên luôn thấy mà không phải cuộn kể cả khi mặt sau thẻ dài (ticket #54). -->
        <div class="actions" class:sticky={type === 'flip' || !!view.feedback}>
          {#if type === 'flip' || view.feedback}
          <div class="primary-row">
          {#if type === 'flip'}
            {#if view.flipped}
              <div class="grades" role="group" aria-label="Nhớ được đến đâu">
                {#each GRADES as g (g.rating)}
                  <button
                    class="grade {g.rating}"
                    disabled={view.busy}
                    aria-label="{g.label}{ivs[g.rating] ? `, ôn lại sau ${ivs[g.rating]}` : ''}"
                    onclick={() => session.grade(g.rating)}
                  >
                    <span class="gl">{g.label}</span>
                    <span class="iv">{ivs[g.rating] ?? ''}</span>
                    <kbd>{g.key}</kbd>
                  </button>
                {/each}
              </div>
            {:else}
              <button class="btn primary lg block" onclick={() => session.flip()}>
                Lật thẻ <kbd class="onprimary">Space</kbd>
              </button>
            {/if}
          {:else if view.feedback}
            <button class="btn primary lg block reveal" disabled={view.busy} onclick={() => session.next()}>
              Tiếp <kbd class="onprimary">Enter</kbd>
            </button>
          {/if}
          </div>
          {/if}

          {#if allowItemActions}
            <div class="secondary" role="group" aria-label="Quản lý mục này">
              <button class="btn sm sec" disabled={view.busy} onclick={() => setItem('known')}>
                <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><path d="M3.5 8.5l3 3 6-7" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" /></svg>
                Đã biết
              </button>
              <button class="btn sm sec drop" disabled={view.busy} onclick={() => setItem('drop')}>
                <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true"><circle cx="8" cy="8" r="5.5" fill="none" stroke="currentColor" stroke-width="1.6" /><path d="M4.2 11.8l7.6-7.6" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" /></svg>
                {isKanji ? 'Bỏ chữ này' : isGrammar ? 'Bỏ mẫu này' : 'Bỏ từ này'}
              </button>
            </div>
          {/if}
        </div>
        </div>
      </div>
    {/key}
  </div>
{/if}

<style>
  /* Sân khấu: thẻ cũ rời đi (position: absolute) nằm chồng lên đúng chỗ thẻ mới. */
  .stage {
    position: relative;
    /* Thẻ trượt ngang không được làm trang xuất hiện thanh cuộn ngang; chừa lề cho bóng thẻ. */
    overflow-x: clip;
    margin: 0 -6px;
    padding: 0 6px;
  }
  .item {
    display: grid;
    gap: 14px;
  }
  .main {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }
  /* Điện thoại: mỗi câu cao tối thiểu bằng màn hình, nút chính (Lật thẻ, 4 nút chấm, Tiếp) đẩy xuống đáy
     nên luôn ở đúng một chỗ giữa các thẻ (giữ thói quen ngón tay), kể cả khi thẻ ngắn. */
  @media (max-width: 767.98px) {
    .main {
      min-height: calc(100dvh - var(--topbar-h) - 68px - env(safe-area-inset-bottom));
    }
  }
  /* Sửa nghĩa sau khi trả lời: gấp gọn, mở khi cần (nội dung AI có thể sai nên luôn có lối sửa). */
  .edit-meaning {
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    padding: 0 14px;
  }
  .edit-meaning[open] {
    padding-bottom: 12px;
  }
  .edit-meaning summary {
    display: flex;
    align-items: center;
    min-height: 44px;
    color: var(--muted);
    font-size: var(--fs-sm);
    font-weight: 600;
    cursor: pointer;
    touch-action: manipulation;
  }

  /* Vùng nút: nút chính («Lật thẻ» và 4 nút chấm cùng chiều cao, để không nhảy giữa các thẻ) rồi
     hàng «Đã biết / Bỏ từ này». */
  .actions {
    display: grid;
    gap: 8px;
    align-content: start;
    margin-top: auto;
  }
  .actions:empty {
    display: none;
  }
  /* Hàng nút chính cao cố định để không nhảy giữa «Lật thẻ» và 4 nút chấm. */
  .primary-row {
    display: grid;
    min-height: 64px;
    align-content: start;
  }
  /* Hàng nút dính đáy màn hình (trên thanh tab ở điện thoại) để thẻ có đáp án dài vẫn chấm được ngay,
     không phải cuộn (cả máy tính: màn 1440×900). */
  /* Nền đặc phía trên hàng nút (cộng dải mờ dần): thẻ dài cuộn bên dưới vẫn có khoảng cách rõ với hàng
     nút, nút không đè sát lên mép thẻ. */
  .actions.sticky {
    position: sticky;
    bottom: calc(var(--tabbar-space) + 8px);
    z-index: 2;
    padding: 14px 0 2px;
    background: var(--bg);
  }
  .actions.sticky::before {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: 100%;
    height: 18px;
    background: linear-gradient(to top, var(--bg), transparent);
    pointer-events: none;
  }

  .grades {
    display: grid;
    grid-template-columns: repeat(4, minmax(0, 1fr));
    gap: 8px;
    animation: lg-rise var(--dur) var(--ease-out) backwards;
  }
  .grade {
    display: grid;
    justify-items: center;
    align-content: center;
    gap: 2px;
    position: relative;
    min-width: 0;
    min-height: 64px;
    padding: 6px 2px;
    border: 1px solid transparent;
    border-radius: 14px;
    font: inherit;
    font-weight: 650;
    cursor: pointer;
    touch-action: manipulation;
    transition:
      transform var(--dur-fast) var(--ease),
      background-color var(--dur-fast),
      border-color var(--dur-fast),
      box-shadow var(--dur) var(--ease);
  }
  .grade:disabled {
    opacity: 0.55;
    cursor: default;
  }
  .grade:not(:disabled):active {
    transform: scale(0.95);
  }
  .gl {
    font-size: var(--fs-md);
    line-height: 1.2;
  }
  /* Khoảng chờ kế tiếp: chữ nhỏ (không dưới 13px), nhạt hơn nhãn nút. */
  .iv {
    font-size: var(--fs-xs);
    font-weight: 500;
    line-height: 1.2;
    opacity: 0.85;
    white-space: nowrap;
  }
  .iv:empty {
    display: none;
  }
  .grade.again {
    background: var(--danger-soft);
    border-color: color-mix(in srgb, var(--danger) 28%, transparent);
    color: var(--danger);
  }
  .grade.hard {
    background: var(--warn-soft);
    border-color: color-mix(in srgb, var(--warn) 28%, transparent);
    color: var(--warn);
  }
  .grade.good {
    background: var(--theme);
    border-color: var(--theme);
    color: #fff;
    box-shadow: 0 1px 2px rgba(5, 70, 52, 0.25), inset 0 1px 0 rgba(255, 255, 255, 0.14);
  }
  .grade.easy {
    background: var(--theme-soft);
    border-color: color-mix(in srgb, var(--theme) 25%, transparent);
    color: var(--theme-ink);
  }
  @media (hover: hover) {
    .grade:not(:disabled):hover {
      transform: translateY(-2px);
      box-shadow: var(--shadow);
    }
    .grade.good:not(:disabled):hover {
      background: var(--theme-ink);
    }
  }
  .grade:focus-visible {
    outline-offset: 3px;
  }

  /* Gợi ý phím tắt: chỉ hiện trên máy có chuột và bàn phím. */
  kbd {
    display: none;
    min-width: 1.7em;
    padding: 0 6px;
    border-radius: 6px;
    border: 1px solid currentColor;
    border-bottom-width: 2px;
    font: inherit;
    font-size: var(--fs-xs);
    font-weight: 600;
    line-height: 1.5;
    text-align: center;
    opacity: 0.6;
  }
  @media (hover: hover) and (pointer: fine) {
    kbd {
      display: inline-block;
    }
    /* Phím tắt nằm ở góc nút, không làm nút cao thêm (giữ vùng nút chấm cố định). */
    .grade kbd {
      display: block;
      position: absolute;
      top: 5px;
      right: 6px;
      min-width: 0;
      padding: 0 5px;
      line-height: 1.35;
    }
  }
  kbd.onprimary {
    margin-left: 4px;
    border-color: rgba(255, 255, 255, 0.55);
    opacity: 0.85;
  }

  /* «Đã biết» / «Bỏ từ này»: hành động phụ, gọn và nhạt hơn nút chấm nhưng rõ là nút bấm. */
  .secondary {
    display: flex;
    justify-content: center;
    gap: 8px;
  }
  .secondary .btn.sec {
    min-height: 36px;
    padding-block: 4px;
  }
  @media (min-width: 768px) {
    .secondary .btn.sec {
      flex: 0 1 200px;
    }
  }
  .btn.sec {
    flex: 1;
    min-width: 0;
    background: transparent;
    border-color: var(--line);
    color: var(--muted);
    font-weight: 500;
  }
  @media (hover: hover) {
    .btn.sec:not(:disabled):hover {
      background: var(--theme-soft);
      color: var(--theme-ink);
    }
    .btn.sec.drop:not(:disabled):hover {
      background: var(--danger-soft);
      border-color: var(--danger);
      color: var(--danger);
    }
  }
</style>

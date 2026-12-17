<script>
  /**
   * Câu đang hiện của một lượt ôn hoặc buổi 5 phút: dựng đúng component theo dạng bài máy chủ chọn
   * (thẻ lật, chọn nghĩa, gõ cách đọc, điền từ vào câu; thẻ ngữ pháp: chọn đáp án, điền chỗ trống, sắp xếp câu,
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
  import WordCloze from './WordCloze.svelte';
  import EditableField from './EditableField.svelte';
  import OverrideBar from './OverrideBar.svelte';
  import GuessBar from './GuessBar.svelte';
  import ReportBar from './ReportBar.svelte';
  import GlossSentence from './GlossSentence.svelte';
  import ItemMenu from './ItemMenu.svelte';
  import ScienceIndicator from './ScienceIndicator.svelte';
  import { scienceDisplay } from '../science-display.svelte.js';
  import { href } from '../router.js';
  import { patternName } from '../grammar-view.js';
  import { modeOf, wrongExample, reteachOf, highlightLiteral } from '../study-extras.js';
  import { rubySegments, readingLine } from '../sentence-ruby.js';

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
  // Chỉ bài đã lưu dạng «điền chỗ trống» và «sắp xếp câu» lưu được câu trả lời thành đáp án hợp lệ («điền từ
  // vào câu» do code dựng, không có bài đã lưu).
  const canSave = $derived(card?.exercise?.exercise_id != null && (type === 'cloze' || type === 'ordering'));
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
    else if ('piece' in r) session.correct(r.piece, r.typed);
    else if ('typed' in r) session.fill(r.typed);
    else if ('order' in r) session.arrange(r.order);
    else if ('pairs' in r) session.match(r.pairs);
  }

  // Nhãn chế độ (Học mới / Ôn / Coach can thiệp), câu ví dụ sau khi sai, khối giảng lại sau câu can thiệp.
  const mode = $derived(modeOf(card));
  const example = $derived(type === 'flip' ? null : wrongExample(card, fb));
  const exampleRuby = $derived(rubySegments(example));
  const exampleReading = $derived(exampleRuby ? null : readingLine(example));
  const reteach = $derived(reteachOf(card, fb));
  const reteachRuby = $derived(rubySegments(reteach?.example ?? null));
  // «Sửa nghĩa» trong menu: chỉ sau khi trả lời (trước đó đáp án còn giữ kín); thẻ lật tự có chỗ sửa ở mặt sau.
  const canEdit = $derived(type !== 'flip' && !!fb && !!card?.word);
  let editing = $state(false);

  // Câu mới: về đầu trang (câu trước dài có thể đã cuộn xuống) và đóng ô sửa nghĩa.
  let lastCardId = null;
  $effect(() => {
    const id = card?.card_id ?? null;
    if (id === lastCardId) return;
    const first = lastCardId === null;
    lastCardId = id;
    editing = false;
    if (!first && typeof window !== 'undefined' && window.scrollY > 0) {
      window.scrollTo({ top: 0, behavior: reduced() ? 'auto' : 'smooth' });
    }
  });

  function setItem(kind) {
    if (!card || view.busy) return;
    const name = card.word?.written ?? card.kanji?.literal ?? (card.grammar ? patternName(card.grammar.pattern, card.grammar.label_vi) : '');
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
    // Menu ba chấm và dòng khoa học tự xử lý phím của chúng.
    if (e.target.closest?.('.item-menu, .sci')) return;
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
        {#if mode || allowItemActions}
          <div class="cardbar">
            {#if mode}<span class="mode-pill {mode.key}" data-testid="card-mode">{mode.label}</span>{/if}
            {#if allowItemActions}
              <ItemMenu
                dropLabel={isKanji ? 'Bỏ chữ này' : isGrammar ? 'Bỏ mẫu này' : 'Bỏ từ này'}
                {canEdit}
                disabled={view.busy}
                onknown={() => setItem('known')}
                ondrop={() => setItem('drop')}
                onedit={() => (editing = true)}
              />
            {/if}
          </div>
        {/if}
        {#if mode?.key === 'intervene' && card.intervene?.note && !fb}
          <p class="intervene-note" data-testid="intervene-note">{card.intervene.note}</p>
        {/if}
        {#if isGrammar && type !== 'flip'}
          <GrammarCard {card} feedback={view.feedback} busy={view.busy} onanswer={answerGrammar} {ladder} hotkeys />
        {:else if type === 'cloze'}
          <WordCloze {card} feedback={view.feedback} busy={view.busy} onanswer={answerGrammar} {ladder} nudge={view.nudge ?? ''} />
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

        <!-- Trả lời sai: dòng khoa học “Phản hồi ngay” chỉ ở chế độ chi tiết, vì đầu lượt (StudyHead) đã có dòng
             khoa học nên chế độ tối giản không lặp lại ở đây. -->
        {#if fb && !fb.correct && !fb.gaveUp && scienceDisplay.mode === 'detail'}
          <ScienceIndicator id="immediate-feedback" situation="wrong_answer" />
        {/if}

        <!-- Trả lời sai: câu ví dụ đã lưu của từ, ngay dưới đáp án đúng (không gọi AI). -->
        {#if example && !reteach}
          <div class="panel example reveal" data-testid="wrong-example">
            <div class="ja sentence">
              <GlossSentence segs={exampleRuby} text={example.text} words={example.support ?? []} />
            </div>
            {#if exampleReading}<div class="ja muted small">{exampleReading}</div>{/if}
            {#if example.translation_vi?.value}<div class="muted small">{example.translation_vi.value}</div>{/if}
          </div>
        {/if}

        <!-- Câu Coach can thiệp (sai lặp lại ở hai ngày học khác nhau): giảng lại điều cốt lõi bằng dữ liệu đã lưu. -->
        {#if reteach?.kind === 'affirm'}
          <div class="panel reteach reveal" data-testid="reteach-affirm">
            <span class="muted small">Lingora Coach</span>
            <strong>{reteach.title}</strong>
            <div class="small">{reteach.text}</div>
          </div>
        {:else if reteach && reteach.kind !== 'grammar'}
          <div class="panel reteach reveal" data-testid="reteach">
            <span class="muted small">{reteach.title}</span>
            <div class="rt-head">
              <strong class="ja">{reteach.head}</strong>
              {#if reteach.reading}<span class="ja muted">{reteach.reading}</span>{/if}
              {#if reteach.hanViet}<span class="hv">{reteach.hanViet}</span>{/if}
            </div>
            {#if reteach.meaning}
              <div>{reteach.meaning.text}{#if reteach.meaning.provisional} <span class="muted small">(tiếng Anh, tạm)</span>{/if}</div>
            {/if}
            {#if reteach.example}
              <div class="ja sentence">
                {#if reteachRuby}
                  {#each reteachRuby.flatMap((s) => s.parts ?? [s]) as seg, i (i)}{#if seg.rt}<ruby>{seg.text}<rt>{seg.rt}</rt></ruby>{:else}{seg.text}{/if}{/each}
                {:else}
                  {reteach.example.text}
                {/if}
              </div>
              {#if reteach.example.translation_vi?.value}<div class="muted small">{reteach.example.translation_vi.value}</div>{/if}
            {/if}
            {#if reteach.mnemonic}<div class="small"><span class="muted">Mẹo nhớ:</span> {reteach.mnemonic}</div>{/if}
            {#if reteach.parts?.length}
              <ul class="rt-words" data-testid="reteach-parts">
                {#each reteach.parts as p (p.literal)}
                  <li>
                    <a class="ja kpart" href={href('kanji', p.literal)}>{p.literal}</a>
                    {#if p.han_viet}<span class="hv">{p.han_viet}</span>{/if}
                    {#if p.meaning}<span class="small">{p.meaning}</span>{/if}
                  </li>
                {/each}
              </ul>
            {/if}
            {#if reteach.words?.length}
              <ul class="rt-words">
                {#each reteach.words as w (w.id)}
                  <li>
                    <span class="ja">{#each highlightLiteral(w.written, reteach.head) as p, i (i)}{#if p.hit}<mark>{p.text}</mark>{:else}{p.text}{/if}{/each}</span>
                    {#if w.reading}<span class="ja muted small">{w.reading}</span>{/if}
                    {#if w.meaning}<span class="small">{w.meaning}</span>{/if}
                  </li>
                {/each}
              </ul>
            {/if}
          </div>
        {/if}

        <!-- «Sửa nghĩa» chọn từ menu ba chấm: nghĩa sai thì sửa ngay tại đây. -->
        {#if canEdit && editing}
          <div class="edit-meaning reveal">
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
          </div>
        {/if}

        <!-- Chấm sai oan thì sửa ngay: ghi thêm bản sửa (lượt gốc giữ nguyên), lịch ôn xếp như đã trả lời «Được». -->
        <OverrideBar fb={fb?.gaveUp || fb?.reported ? null : fb} busy={view.busy} {canSave} oncount={(save) => session.countCorrect(save)} />
        <!-- Câu đúng: đánh giá tự động, sếp hạ được thành «Quên» nếu chỉ đoán (FSRS Rating Policy). -->
        <GuessBar fb={fb?.reported ? null : fb} busy={view.busy} onguess={() => session.markGuessed()} />
        <!-- Bài AI soạn sai đề: sếp báo thì gỡ bài và không tính câu vừa rồi vào đánh giá. -->
        <ReportBar {fb} busy={view.busy} onreport={(reason) => session.reportExercise(reason)} />

        <!-- Nút chính (Lật thẻ, 4 nút chấm, Tiếp) dính đáy màn hình, nên luôn thấy mà không phải cuộn kể
             cả khi mặt sau thẻ dài (ticket #54). «Đã biết / Bỏ từ này» nằm trong menu ba chấm. -->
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
  /* Hàng trên cùng của câu: nhãn chế độ bên trái, menu ba chấm bên phải. */
  .cardbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-height: 40px;
    margin-bottom: -6px;
  }
  .mode-pill {
    display: inline-flex;
    align-items: center;
    min-height: 26px;
    padding: 0 10px;
    border-radius: 999px;
    font-size: var(--fs-xs);
    font-weight: 600;
    background: var(--surface-2);
    color: var(--muted);
  }
  .mode-pill.new {
    background: var(--theme-soft);
    color: var(--theme-ink);
  }
  .mode-pill.intervene {
    background: var(--warn-soft);
    color: var(--warn);
  }
  .cardbar > :global(.item-menu) {
    margin-left: auto;
  }
  .intervene-note {
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--warn-soft);
    font-size: var(--fs-sm);
  }
  /* Câu ví dụ sau khi sai và khối giảng lại: chữ Nhật to vừa, có furigana khi có. */
  .example,
  .reteach {
    display: grid;
    gap: 6px;
  }
  .sentence {
    font-size: var(--fs-lg);
    line-height: 1.9;
  }
  .sentence :global(rt) {
    font-size: 0.55em;
  }
  .reteach {
    border-left: 3px solid var(--warn);
  }
  .rt-head {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 10px;
  }
  .rt-head strong {
    font-size: var(--fs-xl);
  }
  .hv {
    font-weight: 600;
    letter-spacing: 0.02em;
  }
  .rt-words {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: 4px;
  }
  .rt-words li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 10px;
  }
  .kpart {
    font-size: var(--fs-lg);
    font-weight: 650;
    text-decoration: none;
  }
  mark {
    background: var(--theme-soft);
    color: var(--theme-ink);
    border-radius: 3px;
  }
  /* Sửa nghĩa (mở từ menu ba chấm). */
  .edit-meaning {
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    padding: 12px 14px;
  }

  /* Vùng nút chính («Lật thẻ» và 4 nút chấm cùng chiều cao, để không nhảy giữa các thẻ). */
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
  @media (hover: hover) and (pointer: fine) and (min-width: 768px) {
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

</style>

<script>
  /**
   * Daily Classroom: trang giới thiệu một kiến thức mới trước khi hỏi (từ, chữ Hán, mẫu ngữ pháp).
   * Nội dung lấy từ dữ liệu đã lưu đi kèm thẻ (lesson-intro.js); không gọi AI. Sếp đọc xong bấm
   * “Em hiểu rồi” để sang mục kế hoặc vào luyện; đã biết từ trước thì “Kiểm tra luôn” để bỏ phần giới thiệu.
   *
   * Props: intro ({ card, index, total } của ReviewSession), onnext(), onskip().
   */
  import { bridgeOf, introOf, KIND_LABELS } from '../lesson-intro.js';
  import { inWordReading, highlightLiteral } from '../study-extras.js';
  import { rubySegments, readingLine, markSupport } from '../sentence-ruby.js';
  import SupportWords from './SupportWords.svelte';
  import LessonBlock from './LessonBlock.svelte';

  let { intro, onnext = () => {}, onskip = () => {} } = $props();

  const card = $derived(intro.card);
  const it = $derived(introOf(card));
  // C3 · Kết nối kiến thức: điểm giảng của kế hoạch dạy (bản đã chốt của ngày), nối mục mới với mục khác.
  const bridge = $derived(bridgeOf(card));
  const last = $derived(intro.index + 1 >= intro.total);
  const ruby = $derived(markSupport(rubySegments(it?.example ?? null), it?.example?.support));
  const exReading = $derived(ruby ? null : readingLine(it?.example ?? null));

  function onKey(e) {
    if (e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement) return;
    if (e.target.closest?.('nav, a[href], button, summary, .sci') || document.getElementById('more-sheet')) return;
    if (e.key === 'Enter' || e.key === ' ') {
      e.preventDefault();
      onnext();
    }
  }
</script>

<svelte:window onkeydown={onKey} />

{#snippet connection()}
  {#if bridge}
    <section class="panel bridge" data-testid="intro-bridge" aria-label="Kết nối kiến thức">
      <p class="eyebrow">Kết nối kiến thức · {bridge.layoutLabel}</p>
      <h2 class="bridge-title">{bridge.title}</h2>
      <!-- Mỗi loại quan hệ một cách vẽ (máy chủ chọn `layout`): cùng chữ Hán là danh sách dưới chữ chung,
           đối chiếu là hai cột, kết hợp ngữ pháp nối bằng «+», cùng ngữ cảnh là các ô rời, không mũi tên. -->
      {#if bridge.layout === 'same_kanji' && bridge.shared}
        <p class="shared"><span class="ja shared-k">{bridge.shared}</span><span class="muted small">có trong cả {bridge.items.length} từ</span></p>
      {/if}
      <ol class="bridge-items {bridge.layout}">
        {#each bridge.items as b, i (b.id)}
          {#if i > 0 && bridge.layout === 'grammar'}<li class="joint" aria-hidden="true">+</li>{/if}
          <li class="bridge-item" class:current={b.current}>
            <span class="ja b-text">{b.text}</span>
            {#if b.reading}<span class="ja muted small">{b.reading}</span>{/if}
            {#if b.meaning}<span class="small">{b.meaning}</span>{/if}
            {#if b.current}<span class="tag-new small">Học hôm nay</span>{/if}
          </li>
        {/each}
      </ol>
      {#if bridge.anchor}
        <div class="bridge-anchor">
          <p class="ja sentence">{bridge.anchor.ja}</p>
          {#if bridge.anchor.kana}<p class="ja muted small">{bridge.anchor.kana}</p>{/if}
          <p class="small">{bridge.anchor.vi}</p>
          <SupportWords words={bridge.anchor.support} />
        </div>
      {/if}
      <p class="bridge-note">{bridge.text}</p>
    </section>
  {/if}
{/snippet}

{#if it}
  {#key card.item_id}
    <article class="card raised intro reveal" data-testid="lesson-intro" aria-label="Kiến thức mới">
      <div class="top">
        <span class="mode-pill new">Kiến thức mới · {KIND_LABELS[it.kind]}</span>
        <span class="muted small">{intro.index + 1}/{intro.total}</span>
      </div>

      {#if it.kind === 'word'}
        <div class="hero-word">
          <h1 class="ja head">{it.head}</h1>
          {#if it.reading}<p class="ja reading">{it.reading}</p>{/if}
          {#if it.hanViet}<p class="hv">{it.hanViet}</p>{/if}
          {#if it.meaning}
            <!-- Người mới học: nghĩa chính trước, nghĩa khác gập lại (あまり không liệt kê cả “đồ ăn thừa”). -->
            <p class="meaning">{it.meaning.main}{#if it.meaning.provisional} <span class="muted small">(tiếng Anh, tạm)</span>{/if}</p>
            {#if it.meaning.more?.length}
              <details class="more-m">
                <summary class="muted small">Nghĩa khác ({it.meaning.more.length})</summary>
                <p class="small">{it.meaning.more.join('; ')}</p>
              </details>
            {/if}
          {/if}
        </div>
        {@render connection()}
        {#if it.example && !bridge?.anchor}
          <div class="panel">
            <p class="eyebrow">Trong câu</p>
            <div class="ja sentence">
              {#if ruby}
                {#each ruby as seg, i (i)}{#if seg.rt}<ruby class:sup={seg.support}>{seg.text}<rt>{seg.rt}</rt></ruby>{:else}<span class:sup={seg.support}>{seg.text}</span>{/if}{/each}
              {:else}
                {it.example.text}
              {/if}
            </div>
            {#if exReading}<div class="ja muted small">{exReading}</div>{/if}
            {#if it.example.translation_vi?.value}<div class="muted small">{it.example.translation_vi.value}</div>{/if}
            <SupportWords words={it.example.support} />
          </div>
        {/if}
      {:else if it.kind === 'kanji'}
        <div class="hero-word">
          <h1 class="ja head kanji">{it.head}</h1>
          {#if it.hanViet}<p class="hv big">{it.hanViet}</p>{/if}
          {#if it.meaning}
            <p class="meaning">{it.meaning.text}{#if it.meaning.provisional} <span class="muted small">(tiếng Anh, tạm)</span>{/if}</p>
          {/if}
          <p class="muted small readings">
            {#if it.strokes}<span>{it.strokes} nét</span>{/if}
            {#if it.on.length}<span>Âm On: <span class="ja">{it.on.join('・')}</span></span>{/if}
            {#if it.kun.length}<span>Âm Kun: <span class="ja">{it.kun.join('・')}</span></span>{/if}
          </p>
        </div>
        {@render connection()}
        {#if it.words.length}
          <div class="panel">
            <p class="eyebrow">Ghi nhớ qua từ vựng</p>
            <ul class="words">
              {#each it.words as w (w.id)}
                <li>
                  <span class="ja w">{#each highlightLiteral(w.written, it.head) as part, i (i)}{#if part.hit}<mark>{part.text}</mark>{:else}{part.text}{/if}{/each}</span>
                  {#if w.reading}<span class="ja muted small">{w.reading}</span>{/if}
                  {#if w.meaning}<span class="small">{w.meaning}</span>{/if}
                  {#if w.learning}<span class="tag-new small">Sếp đã học</span>{/if}
                  {#if inWordReading(w)}
                    <span class="muted small">chữ {it.head} đọc <span class="ja">{inWordReading(w)}</span></span>
                  {:else if w.reading}
                    <span class="muted small">cách đọc riêng của cả từ</span>
                  {/if}
                </li>
              {/each}
            </ul>
          </div>
        {/if}
        {#if it.manyReadings}
          <p class="note small"><strong>Sếp cần chú ý:</strong> chữ {it.head} có nhiều cách đọc. Mình học cách đọc qua từng từ cụ thể, không cần nhớ hết các âm ngay.</p>
        {/if}
        {#if it.mnemonic}<p class="small"><strong>Mẹo nhớ:</strong> {it.mnemonic}</p>{/if}
      {:else}
        <div class="hero-word">
          <h1 class="ja head">{it.head}</h1>
          {#if it.meaning}
            <p class="meaning">{it.meaning.text}{#if it.meaning.provisional} <span class="muted small">(tiếng Anh, tạm)</span>{/if}</p>
          {/if}
        </div>
        {@render connection()}
        {#if it.lesson}
          <LessonBlock lesson={it.lesson} selfId={card.item_id} />
        {:else if it.explanation}
          <div class="panel"><p class="explain">{it.explanation}</p></div>
        {:else}
          <p class="muted small">Mẫu này chưa có bài giảng đã soạn. Sếp làm thử câu kế tiếp; trả lời xong em hiện đáp án và lời giải thích.</p>
        {/if}
      {/if}

      <div class="actions">
        <button class="btn primary lg block" type="button" onclick={onnext}>
          {last ? 'Em hiểu rồi, luyện thử' : 'Em hiểu rồi, học tiếp'}
        </button>
        <button class="btn link" type="button" onclick={onskip}>Sếp biết rồi? Kiểm tra luôn</button>
      </div>
    </article>
  {/key}
{/if}

<style>
  /* Từ hỗ trợ chưa học trong câu: gạch chân chấm, chú thích ngay dưới câu. */
  .sup {
    text-decoration: underline dotted var(--warn, #c98a1b);
    text-underline-offset: 4px;
  }
  .intro {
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
  .hero-word {
    display: grid;
    gap: 4px;
    justify-items: center;
    text-align: center;
    padding: 6px 0 2px;
  }
  .head {
    margin: 0;
    font-size: clamp(2rem, 9vw, 2.75rem);
    line-height: 1.2;
    overflow-wrap: anywhere;
  }
  .head.kanji {
    font-size: clamp(3.5rem, 18vw, 5rem);
    line-height: 1.1;
  }
  .reading {
    margin: 0;
    font-size: var(--fs-lg);
    color: var(--muted);
  }
  .hv {
    margin: 0;
    font-size: var(--fs-sm);
    font-weight: 650;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--theme-ink);
  }
  .hv.big {
    font-size: var(--fs-lg);
  }
  .meaning {
    margin: 4px 0 0;
    font-size: var(--fs-lg);
    font-weight: 600;
  }
  .readings {
    margin: 4px 0 0;
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 4px 14px;
  }
  .panel {
    display: grid;
    gap: 6px;
    padding: 12px 14px;
    border-radius: var(--radius);
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .eyebrow {
    margin: 0;
  }
  .sentence {
    font-size: var(--fs-lg);
    line-height: 2;
  }
  .words {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 10px;
  }
  .words li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 10px;
  }
  .words .w {
    font-size: var(--fs-lg);
    font-weight: 600;
  }
  .words mark {
    background: none;
    color: var(--theme-ink);
  }
  .note {
    margin: 0;
    padding: 10px 12px;
    border-radius: var(--radius-sm);
    background: var(--warn-soft);
  }
  .bridge {
    gap: 10px;
    border-color: var(--theme-soft);
  }
  .bridge-title {
    margin: 0;
    font-size: var(--fs-lg);
    line-height: 1.3;
  }
  .bridge-items {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    align-items: stretch;
    gap: 6px;
  }
  /* Cùng chữ Hán: mỗi từ một hàng dưới chữ chung (không chia chữ xuống nhiều dòng trong ô hẹp). */
  .bridge-items.same_kanji {
    display: grid;
    grid-template-columns: 1fr;
  }
  .bridge-items.same_kanji .bridge-item {
    grid-template-columns: auto auto 1fr;
    align-items: baseline;
    justify-items: start;
    text-align: left;
    column-gap: 10px;
  }
  /* Đối chiếu: các cột ngang hàng. */
  .bridge-items.contrast .bridge-item {
    flex: 1 1 120px;
  }
  .shared {
    margin: 0;
    display: flex;
    align-items: baseline;
    gap: 10px;
  }
  .shared-k {
    font-size: 2rem;
    font-weight: 700;
    line-height: 1;
    color: var(--theme-ink);
  }
  .joint {
    align-self: center;
    color: var(--muted);
    font-weight: 700;
  }
  .tag-new {
    justify-self: start;
    padding: 0 6px;
    border-radius: 999px;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-weight: 600;
  }
  .bridge-items:not(.same_kanji) .tag-new {
    justify-self: center;
  }
  .more-m {
    margin-top: 2px;
  }
  .more-m summary {
    cursor: pointer;
  }
  .more-m p {
    margin: 4px 0 0;
  }
  .bridge-item {
    flex: 1 1 96px;
    min-width: 0;
    display: grid;
    gap: 2px;
    align-content: start;
    justify-items: center;
    text-align: center;
    padding: 8px 6px;
    border-radius: var(--radius-sm);
    background: var(--surface);
    border: 1px solid var(--line);
  }
  .bridge-item.current {
    border-color: var(--theme-ink);
  }
  .b-text {
    font-size: var(--fs-lg);
    font-weight: 650;
  }
  .bridge-item .small {
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    overflow-wrap: anywhere;
  }
  /* Từ tiếng Nhật không bẻ giữa chừng (アパート, 出かける từng bị chia nhiều dòng). */
  .b-text {
    word-break: keep-all;
    white-space: nowrap;
  }
  .bridge-anchor {
    display: grid;
    gap: 2px;
  }
  .bridge-anchor p {
    margin: 0;
  }
  .bridge-note {
    margin: 0;
    padding-left: 10px;
    border-left: 3px solid var(--theme-ink);
    line-height: 1.5;
  }
  .explain {
    margin: 0;
    line-height: 1.6;
    white-space: pre-line;
  }
  .actions {
    display: grid;
    gap: 4px;
    justify-items: center;
  }
</style>

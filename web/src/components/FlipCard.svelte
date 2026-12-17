<script>
  import FillBadge from './FillBadge.svelte';
  import { href } from '../router.js';
  import EditableField from './EditableField.svelte';
  import AiNote from './AiNote.svelte';
  import { aiFieldsOfWord, aiFieldsOfKanji, aiFieldsOfGrammar } from '../ai-origin.js';
  import { rubySegments, readingLine } from '../sentence-ruby.js';
  import { studyHanViet, highlightLiteral, inWordReading } from '../study-extras.js';
  import { patternName } from '../grammar-view.js';

  /**
   * Thẻ lật. card: một phần tử của hàng đợi ôn (`word` cho thẻ từ, `kanji` cho thẻ kanji);
   * flipped: đã lật chưa; onflip: bấm để lật; onmeaningsaved(value): sếp vừa sửa nghĩa tiếng Việt
   * ở mặt sau.
   *
   * Kỹ năng: meaning (nhìn từ nhớ nghĩa), reading (nhìn chữ nhớ cách đọc), recall (nhìn nghĩa nhớ
   * từ), kanji (nhìn chữ nhớ nghĩa và âm Hán Việt), usage (mẫu ngữ pháp: nhớ nghĩa và cách dùng;
   * dùng khi mẫu chưa có bài tập dựng sẵn).
   */
  let { card, flipped, onflip, onmeaningsaved = () => {} } = $props();

  const SKILL_LABEL = {
    meaning: 'Hiểu nghĩa',
    reading: 'Đọc được',
    recall: 'Nhìn nghĩa nhớ từ',
    kanji: 'Kanji',
    usage: 'Dùng trong câu',
  };

  const word = $derived(card.word ?? null);
  const kanji = $derived(card.kanji ?? null);
  const grammar = $derived(card.grammar ?? null);
  const grammarVi = $derived(grammar?.meanings_vi?.value?.length ? grammar.meanings_vi : null);
  const kanaOnly = $derived(word ? word.written === word.reading : false);
  const vi = $derived(word?.meanings_vi?.value?.length ? word.meanings_vi : null);
  // Chưa có nghĩa soạn đủ: nghĩa dịch nhanh tiếng Việt, không có nữa mới tới nghĩa tiếng Anh tạm.
  const glossVi = $derived(vi ? '' : (word?.gloss_vi?.value?.trim() ?? ''));
  const meanings = $derived(vi ? vi.value : glossVi ? [glossVi] : (word?.meanings ?? []));
  const kanjiVi = $derived(kanji?.meanings_vi?.value?.length ? kanji.meanings_vi : null);
  const warning = $derived(word?.han_viet_warning?.value ? word.han_viet_warning : null);
  const example = $derived(word?.examples?.[0] ?? null);
  // Cách đọc của câu ví dụ: furigana từng chữ nếu có, không thì một dòng kana (chỉ khi đã lưu).
  const exampleRuby = $derived(rubySegments(example));
  const exampleReading = $derived(exampleRuby ? null : readingLine(example));
  // Trường sếp vừa sửa ngay trên thẻ (máy chủ chưa gửi lại): không còn là chữ AI soạn.
  let edited = $state({});
  // MỘT dấu «do Lingora Coach soạn» cho cả mặt sau, chỉ liệt kê phần AI soạn đang hiện.
  const aiFields = $derived(
    grammar ? aiFieldsOfGrammar(grammar, edited) : kanji ? aiFieldsOfKanji(kanji) : aiFieldsOfWord(word),
  );
  const aiMnemonic = $derived(!!kanji && aiFields.includes('mẹo nhớ'));
  // Chữ dài (cụm từ, mẫu ngữ pháp) thì hạ cỡ để không tràn thẻ trên điện thoại.
  const grammarName = $derived(grammar ? patternName(grammar.pattern, grammar.label_vi) : '');
  const frontText = $derived(grammarName || (kanji?.literal ?? word?.written ?? ''));
  const long = $derived([...frontText].length > 4);
  // Cách đọc nhỏ phía trên chữ (cùng vị trí ở hai mặt để chữ không nhảy khi lật): thẻ «đọc được» thì
  // cách đọc là đáp án nên chỉ hiện ở mặt sau, dưới chữ.
  const readingAbove = $derived(!!word && !kanaOnly && card.skill !== 'reading' && card.skill !== 'recall');
  const readingAnswer = $derived(!!word && !kanaOnly && card.skill === 'reading');
  const homograph = $derived(card.skill === 'reading' ? (card.exercise?.homograph ?? null) : null);
  // Thẻ «nhìn nghĩa nhớ từ»: mặt trước hỏi bằng nghĩa; mặt sau chữ (kèm cách đọc) vào đúng chỗ đó.
  const backReadingAbove = $derived(!!word && !kanaOnly && card.skill !== 'reading');
  const prompt = $derived(
    card.skill === 'usage'
      ? 'Mẫu này nghĩa là gì, dùng khi nào? Nghĩ một câu ví dụ rồi lật thẻ.'
      : card.skill === 'kanji'
        ? 'Chữ này nghĩa là gì, âm Hán Việt là gì?'
        : card.skill === 'recall'
          ? 'Từ tiếng Nhật nào mang nghĩa này?'
          : card.skill !== 'reading'
            ? 'Từ này nghĩa là gì?'
            : kanaOnly
              ? 'Đọc to từ này (viết bằng kana), rồi lật để kiểm tra.'
              : 'Từ này đọc thế nào?',
  );
</script>

<div class="scene">
  <div class="flip" class:flipped>
    <!-- Mặt trước: cả thẻ là một nút lật. -->
    <div
      class="face front card raised"
      class:out={flipped}
      role="button"
      tabindex={flipped ? -1 : 0}
      inert={flipped}
      aria-label="Bấm để lật thẻ"
      onclick={() => !flipped && onflip()}
      onkeydown={(e) => {
        if (!flipped && (e.key === 'Enter' || e.key === ' ')) {
          e.preventDefault();
          onflip();
        }
      }}
    >
      <div class="meta">
        <span class="badge">{SKILL_LABEL[card.skill] ?? card.skill}</span>
        {#if word?.jlpt_level}<span class="badge">N{word.jlpt_level}</span>{/if}
        {#if grammar?.level}<span class="badge">N{grammar.level}</span>{/if}
        <!-- Thẻ mới của từ đã học là một kỹ năng mới, không phải từ mới. -->
        {#if card.state === 'new'}<span class="badge ok">{card.mode && card.mode !== 'new' ? 'Kỹ năng mới' : 'Mới'}</span>{/if}
        <FillBadge {card} />
      </div>

      <!-- Vùng chữ: cùng chỗ, cùng cỡ ở mặt sau. -->
      <div class="zone">
        {#if grammar}
          <div class="written pattern ja" class:long>{grammarName}</div>
        {:else if kanji}
          <div class="written ja">{kanji.literal}</div>
        {:else if card.skill === 'recall'}
          <div class="recall-meaning">{meanings.join('; ')}</div>
          {#if !vi}<div class="muted small">Nghĩa tiếng Anh, tạm</div>{/if}
        {:else}
          {#if readingAbove}
            <div class="reading ja">{word.reading}</div>
          {/if}
          <div class="written ja" class:long>{word.written}</div>
        {/if}
      </div>
      {#if homograph}
        <!-- Một chữ viết, nhiều từ (方: かた, ほう): nghĩa và câu đã lưu cho biết đang hỏi từ nào. -->
        <div class="which" data-testid="flip-context">
          {#if meanings.length}<p>“{meanings.slice(0, 2).join('; ')}”</p>{/if}
          {#if homograph.sentence}<p class="ja">{homograph.sentence}</p>{/if}
        </div>
      {/if}
      <p class="prompt muted">{prompt}</p>

      <div class="hint faint small">
        <span class="touch">Chạm vào thẻ để xem đáp án</span>
        <span class="keys"><kbd>Space</kbd> để lật thẻ</span>
      </div>
    </div>

    <!-- Mặt sau: đáp án. Chưa lật thì không nhận chạm hay phím Tab (inert). -->
    <div class="face back card raised" class:out={!flipped} inert={!flipped} aria-hidden={!flipped}>
      <div class="meta">
        <span class="badge">{SKILL_LABEL[card.skill] ?? card.skill}</span>
        {#if word?.jlpt_level}<span class="badge">N{word.jlpt_level}</span>{/if}
        {#if grammar?.level}<span class="badge">N{grammar.level}</span>{/if}
        <span class="badge ok">Đáp án</span>
      </div>

      <!-- 1. Chữ tiếng Nhật: đúng chỗ của mặt trước. -->
      <div class="zone">
        {#if grammar}
          <div class="written pattern ja" class:long>{grammarName}</div>
        {:else if kanji}
          <div class="written ja">{kanji.literal}</div>
        {:else}
          {#if backReadingAbove}
            <div class="reading ja">{word.reading}</div>
          {/if}
          <div class="written ja" class:long>{word.written}</div>
        {/if}
      </div>

      <div class="answer">
        {#if grammar}
          <!-- 2. Nghĩa. -->
          <div class="gmeaning">
            {#if grammarVi}
              {grammarVi.value.join('; ')}
            {:else if grammar.meaning_en}
              {grammar.meaning_en} <span class="muted small">(tiếng Anh, tạm)</span>
            {/if}
          </div>
          <!-- Giải thích sai thì sửa ngay tại đây; AI soạn lại cũng không ghi đè bản đã sửa. -->
          <div class="detail edit-wrap">
            <EditableField
              itemId={grammar.id}
              field="explanation_vi"
              label="Giải thích"
              multiline
              value={grammar.explanation_vi?.value ?? ''}
              origin={grammar.explanation_vi?.origin ?? ''}
              placeholder="Chưa có giải thích (AI soạn ở nền, hoặc tự viết)"
              quiet
              onsaved={() => (edited = { ...edited, explanation_vi: true })}
            />
          </div>
          {#if grammar.explanation_alt?.value}
            <details class="quiet-details">
              <summary>Cách giảng khác</summary>
              <p>{grammar.explanation_alt.value}</p>
            </details>
          {/if}
          <a class="more small" href={href('grammar', String(grammar.id))}>Xem mẫu này</a>
        {:else if kanji}
          <!-- 2. Âm Hán Việt và nghĩa. -->
          <div class="hanviet">
            {#if studyHanViet(kanji).text}
              {studyHanViet(kanji).text}
            {:else if studyHanViet(kanji).unverified}
              <!-- Âm chỉ do AI đoán: không hiện khi học (xem và sửa ở trang chữ Hán). -->
              <span class="muted small hv-note" data-testid="hv-unverified">Âm Hán Việt: chưa xác thực</span>
            {:else if kanji.han_viet_origin}
              <span class="muted small">Không có âm Hán Việt</span>
            {:else}
              <span class="muted small">Âm Hán Việt: chưa có</span>
            {/if}
          </div>
          {#if kanjiVi}
            <div class="gmeaning">{kanjiVi.value.join('; ')}</div>
          {:else if kanji.meanings.length}
            <div class="gmeaning">{kanji.meanings.join('; ')} <span class="muted small">(tiếng Anh, tạm)</span></div>
          {/if}
          <div class="quiet">
            {#if kanji.on.length || kanji.kun.length}
              <div class="ja readings">
                {#if kanji.on.length}On: {kanji.on.join('、')}{/if}
                {#if kanji.kun.length}&nbsp;· Kun: {kanji.kun.join('、')}{/if}
              </div>
            {/if}
            {#if kanji.mnemonic?.value}
              <div class="mnemonic">
                <span class="label">Mẹo nhớ</span>
                <div>{kanji.mnemonic.value}</div>
              </div>
            {/if}
          </div>
          <!-- 2–4 từ chứa chữ (từ sếp đang học trước), kèm cách đọc của chữ trong từng từ khi xác định được. -->
          {#if kanji.words?.length}
            <ul class="kwords" data-testid="kanji-words">
              {#each kanji.words as w (w.id)}
                <li>
                  <span class="ja kw">{#each highlightLiteral(w.written, kanji.literal) as p, i (i)}{#if p.hit}<mark>{p.text}</mark>{:else}{p.text}{/if}{/each}</span>
                  {#if w.reading && w.reading !== w.written}<span class="ja muted small">{w.reading}</span>{/if}
                  {#if w.kanji_reading}<span class="ja kr small" title={w.kanji_reading_base ? `Âm ${w.kanji_reading_base} biến đổi trong từ này` : `Cách đọc của ${kanji.literal} trong từ này`}>{kanji.literal}: {inWordReading(w)}</span>{/if}
                  {#if w.meaning}<span class="small">{w.meaning}</span>{/if}
                  {#if w.learning}<span class="badge small">đang học</span>{/if}
                </li>
              {/each}
            </ul>
          {/if}
          <a class="more small" href={href('kanji', kanji.literal)}>Xem chữ này</a>
        {:else}
          {#if readingAnswer}
            <div class="answer-reading ja">{word.reading}</div>
          {/if}
          {#if word.also_read?.length}
            <p class="muted small">Cũng đọc là <span class="ja">{word.also_read.join('、')}</span></p>
          {/if}
          <!-- 2. Nghĩa tiếng Việt: to, ở giữa. Sửa và nhãn AI nằm ngay dưới, nhỏ và nhạt. -->
          <div class="edit-wrap main-meaning">
            <EditableField
              itemId={word.id}
              field="meanings_vi"
              label="Nghĩa tiếng Việt"
              list
              value={vi?.value ?? []}
              origin={vi?.origin ?? ''}
              placeholder={meanings.slice(0, 3).join('; ') || 'Chưa có'}
              quiet
              onsaved={onmeaningsaved}
            />
          </div>
          {#if !vi && card.skill !== 'recall'}
            {#if glossVi}
              <p class="muted small">Nghĩa ngắn do AI dịch.</p>
            {:else if word.meanings.length > 0}
              <p class="muted small">Nghĩa tiếng Anh (JMdict), dùng tạm khi chưa có nghĩa tiếng Việt.</p>
            {:else}
              <p class="muted">Chưa có nghĩa trong dữ liệu.</p>
            {/if}
          {/if}
          <!-- 3. Một câu ví dụ. -->
          {#if example}
            <div class="example">
              <div class="ja sentence">
                {#if exampleRuby}
                  {#each exampleRuby.flatMap((s) => s.parts ?? [s]) as seg, i (i)}{#if seg.rt}<ruby>{seg.text}<rt>{seg.rt}</rt></ruby>{:else}{seg.text}{/if}{/each}
                {:else}
                  {example.text}
                {/if}
              </div>
              {#if exampleReading}<div class="ja reading-line muted small" data-testid="example-reading">{exampleReading}</div>{/if}
              {#if example.translation_vi}
                <div class="muted small">
                  {example.translation_vi.value}
                </div>
              {/if}
            </div>
          {/if}
          <!-- 4. Thông tin phụ: Hán Việt, cảnh báo, chữ Hán trong từ. -->
          {#if word.han_viet?.value || warning || word.kanji.length}
            <div class="quiet">
              {#if word.han_viet?.value}
                <div class="fact">
                  <span class="label">Hán Việt</span>
                  <strong class="hv">{word.han_viet.value}</strong>
                </div>
              {/if}
              {#if warning}
                <div class="warning">
                  <span class="ic" aria-hidden="true">⚠</span>
                  <span class="txt">{warning.value}</span>
                </div>
              {/if}
              {#if word.kanji.length}
                <div class="fact">
                  <span class="label">Chữ Hán trong từ</span>
                  <div class="chips">
                    {#each word.kanji as k (k)}
                      <a class="chip ja" href={href('kanji', k)}>{k}</a>
                    {/each}
                  </div>
                </div>
              {/if}
            </div>
          {/if}
        {/if}
      </div>
      <AiNote fields={aiFields} mnemonic={aiMnemonic} />
    </div>
  </div>
</div>

<style>
  .which {
    display: grid;
    gap: 2px;
    text-align: center;
    font-size: var(--fs-lg);
  }
  .which p {
    margin: 0;
  }
  /* Lật thật: hai mặt xếp chồng trong cùng một ô lưới (thẻ cao bằng mặt cao hơn, không giật chiều
     cao khi lật), xoay quanh trục dọc. Giảm chuyển động thì app.css làm phép xoay thành tức thì. */
  .scene {
    perspective: 1600px;
  }
  .flip {
    position: relative;
    display: grid;
    transform-style: preserve-3d;
    transition: transform var(--dur-slow) var(--ease-out);
  }
  .flip.flipped {
    transform: rotateY(180deg);
  }
  /* Thẻ cao vừa nội dung của mặt đang hiện (ticket #54: mặt trước không còn khoảng trống lớn theo
     chiều cao mặt sau). Mặt đang úp ra khỏi dòng chảy, phủ đúng khung của mặt đang hiện. */
  .face {
    grid-area: 1 / 1;
    display: grid;
    align-content: start;
    gap: 12px;
    backface-visibility: hidden;
    -webkit-backface-visibility: hidden;
  }
  .face.out {
    position: absolute;
    inset: 0;
    overflow: hidden;
  }
  @media (min-width: 768px) {
    .face {
      padding: 22px 28px;
    }
  }
  .back {
    transform: rotateY(180deg);
  }

  .meta {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  /* Vùng chữ tiếng Nhật: dùng chung hai mặt, cùng vị trí và cỡ chữ nên không nhảy khi lật. */
  .zone {
    display: grid;
    justify-items: center;
    align-content: center;
    gap: 2px;
    min-height: 8rem;
    text-align: center;
  }
  .reading {
    font-size: var(--fs-lg);
    color: var(--muted);
    letter-spacing: 0.04em;
  }
  .written {
    font-size: clamp(3rem, 13vw, 4.25rem);
    font-weight: 600;
    line-height: 1.15;
    word-break: keep-all;
    text-wrap: balance;
  }
  .written.long {
    font-size: clamp(2.25rem, 9vw, 3rem);
  }
  .recall-meaning {
    font-size: var(--fs-2xl);
    font-weight: 650;
    line-height: 1.3;
  }

  /* ---- Mặt trước ---- */
  .front {
    grid-template-rows: auto auto 1fr auto;
    cursor: pointer;
    user-select: none;
    -webkit-user-select: none;
    transition: border-color var(--dur-fast);
  }
  @media (hover: hover) {
    .front:hover {
      border-color: var(--theme);
    }
  }
  .front:focus-visible {
    outline-offset: 3px;
  }
  .prompt {
    margin: 0;
    justify-self: center;
    max-width: 34ch;
    text-align: center;
  }
  .hint {
    text-align: center;
  }
  /* Chạm trên điện thoại, phím tắt trên máy có chuột. */
  .keys {
    display: none;
  }
  @media (hover: hover) and (pointer: fine) and (min-width: 768px) {
    .touch {
      display: none;
    }
    .keys {
      display: inline;
    }
  }
  kbd {
    display: inline-block;
    min-width: 1.7em;
    padding: 1px 7px;
    border: 1px solid var(--line-strong);
    border-bottom-width: 2px;
    border-radius: 6px;
    background: var(--surface-2);
    color: var(--muted);
    font: inherit;
    font-size: var(--fs-xs);
    font-weight: 600;
    text-align: center;
  }

  /* ---- Mặt sau: chữ Nhật (zone) → nghĩa (to) → ví dụ → thông tin phụ (nhạt) ---- */
  .answer {
    display: grid;
    gap: 12px;
    align-content: start;
    -webkit-user-select: text;
    user-select: text;
  }
  .answer-reading {
    text-align: center;
    font-size: clamp(1.75rem, 7vw, 2.25rem);
    font-weight: 600;
    color: var(--theme);
    line-height: 1.2;
  }
  .gmeaning {
    text-align: center;
    font-size: var(--fs-2xl);
    font-weight: 650;
    line-height: 1.3;
  }
  .hanviet {
    text-align: center;
    font-size: var(--fs-2xl);
    font-weight: 750;
    color: var(--theme);
    text-transform: uppercase;
    letter-spacing: 0.02em;
  }

  /* Nghĩa chính: nghĩa tiếng Việt to, giữa thẻ (trường sửa tay do EditableField dựng). «Sửa» và nhãn
     «Lingora Coach soạn» xuống hàng dưới, nhỏ, vẫn dùng được (vùng chạm 44px). */
  .main-meaning {
    text-align: center;
  }
  .main-meaning :global(.ef) {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    align-items: center;
    gap: 0 10px;
  }
  .main-meaning :global(.ef .label) {
    order: 2;
  }
  .main-meaning :global(.ef .label > span:first-child) {
    display: none;
  }
  .main-meaning :global(.view) {
    display: contents;
  }
  .main-meaning :global(.val) {
    order: 1;
    flex: 1 1 100%;
    justify-content: center;
  }
  .main-meaning :global(.value) {
    font-size: clamp(1.5rem, 6.4vw, 1.9rem);
    font-weight: 650;
    line-height: 1.3;
    text-align: center;
  }
  .main-meaning :global(.edit) {
    order: 3;
    margin: -6px 0;
    color: var(--muted);
    font-weight: 500;
  }
  .main-meaning :global(form) {
    order: 1;
    flex: 1 1 100%;
    text-align: left;
  }

  .detail {
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    border: 1px solid var(--line);
  }
  .hv-note {
    font-weight: 500;
    letter-spacing: 0;
    text-transform: none;
  }
  .kwords {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: 6px;
    text-align: left;
  }
  .kwords li {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 10px;
  }
  .kw {
    font-size: var(--fs-lg);
    font-weight: 600;
  }
  .kw mark {
    background: var(--theme-soft);
    color: var(--theme-ink);
    border-radius: 3px;
  }
  .kr {
    color: var(--theme-ink);
  }
  .example {
    padding: 10px 14px;
    border-left: 3px solid var(--line-strong);
    line-height: 1.55;
  }
  .example .reading-line {
    margin-top: 2px;
    letter-spacing: 0.03em;
  }
  .example .sentence :global(rt) {
    font-size: 0.55em;
    color: var(--muted);
  }
  .example .ja {
    font-size: var(--fs-lg);
  }
  .label {
    margin-bottom: 2px;
    color: var(--muted);
    font-size: var(--fs-sm);
  }

  /* Khối phụ: Hán Việt, cảnh báo, chữ Hán — nhạt hơn nghĩa và ví dụ. */
  .quiet {
    display: grid;
    gap: 10px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
    color: var(--muted);
    font-size: var(--fs-sm);
  }
  .quiet:empty {
    display: none;
  }
  .readings {
    text-align: center;
  }
  .fact {
    display: flex;
    align-items: center;
    flex-wrap: wrap;
    gap: 4px 10px;
  }
  .fact .label {
    margin: 0;
  }
  .hv {
    font-weight: 700;
    color: var(--theme);
    text-transform: uppercase;
  }
  .warning {
    display: flex;
    align-items: baseline;
    gap: 8px;
    background: var(--warn-soft);
    color: var(--warn);
    border-radius: var(--radius-sm);
    padding: 8px 12px;
  }
  .warning .ic {
    flex: none;
  }
  .warning .txt {
    min-width: 0;
  }
  .mnemonic {
    line-height: 1.55;
  }
  .quiet-details {
    color: var(--muted);
    font-size: var(--fs-sm);
  }
  .quiet-details summary {
    display: flex;
    align-items: center;
    min-height: 44px;
    font-weight: 600;
    cursor: pointer;
  }
  .quiet-details p {
    margin: 0 0 6px;
    white-space: pre-wrap;
  }
  .more {
    justify-self: center;
    display: inline-flex;
    align-items: center;
    min-height: 44px;
    font-weight: 600;
    text-decoration: none;
  }
</style>

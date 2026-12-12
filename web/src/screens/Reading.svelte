<script>
  /**
   * Reading Studio (Coach đợt 6): một đoạn văn (Lingora Coach viết từ mục sếp đang học, hoặc trích
   * nguyên văn tài liệu của sếp) kèm 2–3 câu hỏi chọn đáp án. Nộp là chấm ngay; kết quả vào hồ sơ
   * “Đọc hiểu”, không tạo thẻ ôn.
   *
   * Hai chế độ:
   *   Học: bật tắt furigana, chạm từ để tra nghĩa (nghĩa đã lưu trong kho, không gọi AI), dịch từng
   *        câu, tô từ và mẫu ngữ pháp sếp đang học hoặc đã học.
   *   Luyện thi: không furigana, không tra, không dịch; có đồng hồ. Nộp xong thì xem lại như chế độ Học.
   * Sau khi nộp, mỗi câu hỏi chỉ ra câu dẫn chứng trong đoạn văn.
   * Bài soạn theo khuôn cũ (không có tách câu) chỉ hiện đoạn văn liền; furigana, tra từ, dịch từng
   * câu và câu dẫn chứng được ẩn.
   */
  import { patternName } from '../grammar-view.js';
  import { plainQuotes } from '../text-decode.js';
  import { onMount, tick } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import { href } from '../router.js';
  import AnswerOption from '../components/AnswerOption.svelte';
  import ResultBanner from '../components/ResultBanner.svelte';
  import Segmented from '../components/Segmented.svelte';
  import { answerKeyAction, hotkeyLabel } from '../answer-keys.js';
  import { markChoices } from '../choice-mark.js';
  import { MODES, wordRuby, sentenceSegments, evidenceOf, evidenceMap, formatClock, markLabel } from '../reading-view.js';

  const MODE_KEY = 'lingora.reading.mode';
  const FURI_KEY = 'lingora.reading.furigana';
  const store = typeof localStorage !== 'undefined' ? localStorage : null;
  const saved = (k, d) => {
    try {
      return store?.getItem(k) ?? d;
    } catch {
      return d;
    }
  };
  const save = (k, v) => {
    try {
      store?.setItem(k, v);
    } catch {
      // Không lưu được tuỳ chọn thì lần sau về mặc định.
    }
  };

  let next = $state(null);
  let error = $state('');
  let busy = $state(false);
  let choices = $state({});
  let answeredAt = $state({});
  let result = $state(null);
  let shownAt = $state(0);
  let nowTick = $state(0);
  // Nút “Nộp bài”: chọn đủ câu thì tiêu điểm chuyển về đây, để Enter / Space nộp bài kể cả khi vừa
  // bấm chuột vào phương án (tiêu điểm ở lại nút phương án thì Enter sẽ chọn lại phương án đó).
  let submitBtn = $state(null);

  let mode = $state(saved(MODE_KEY, 'study') === 'exam' ? 'exam' : 'study');
  let furigana = $state(saved(FURI_KEY, '1') !== '0');
  // Câu đang mở bản dịch (chỉ số câu) và từ đang tra { s, w }.
  let openVi = $state(new Set());
  let picked = $state(null);

  const POLL_MS = 5000;
  let timer = null;
  let clock = null;
  let closed = false;

  async function load() {
    error = '';
    result = null;
    choices = {};
    answeredAt = {};
    openVi = new Set();
    picked = null;
    try {
      next = await api.readingNext();
      shownAt = Date.now();
      nowTick = shownAt;
    } catch (e) {
      error = e.message;
    }
    clearTimeout(timer);
    if (!closed && next?.status === 'pending' && next.ai_enabled) timer = setTimeout(load, POLL_MS);
  }

  onMount(() => {
    load();
    clock = setInterval(() => (nowTick = Date.now()), 1000);
    return () => {
      closed = true;
      clearTimeout(timer);
      clearInterval(clock);
    };
  });

  function setMode(v) {
    mode = v;
    save(MODE_KEY, v);
    picked = null;
  }
  function toggleFurigana() {
    furigana = !furigana;
    save(FURI_KEY, furigana ? '1' : '0');
  }
  function toggleVi(i) {
    const s = new Set(openVi);
    if (s.has(i)) s.delete(i);
    else s.add(i);
    openVi = s;
  }

  function pick(qid, option) {
    if (result) return;
    choices = { ...choices, [qid]: option };
    answeredAt = { ...answeredAt, [qid]: Date.now() - shownAt };
    if (passage?.questions.every((q) => choices[q.id] !== undefined)) tick().then(() => submitBtn?.focus());
  }

  const passage = $derived(next?.passage ?? null);
  const sentences = $derived(passage?.sentences ?? null);
  const studio = $derived(Array.isArray(sentences) && sentences.length > 0);
  const answeredCount = $derived(passage ? passage.questions.filter((q) => choices[q.id] !== undefined).length : 0);
  const complete = $derived(passage ? passage.questions.every((q) => choices[q.id] !== undefined) : false);
  // Luyện thi: khoá tra cứu tới khi nộp. Nộp xong thì xem lại như chế độ Học.
  const locked = $derived(mode === 'exam' && !result);
  const showFuri = $derived(studio && furigana && !locked);
  const evMap = $derived(evidenceMap(result, passage?.questions));
  const elapsed = $derived(result ? result.elapsed_ms : Math.max(0, nowTick - shownAt));
  const pickedWord = $derived(picked ? (sentences?.[picked.s]?.words?.[picked.w] ?? null) : null);

  async function submit() {
    busy = true;
    error = '';
    const spent = Math.max(0, Date.now() - shownAt);
    try {
      const r = await api.readingAnswer(passage.id, {
        response_ms: spent,
        answers: passage.questions.map((q) => ({
          question_id: q.id,
          choice: choices[q.id],
          response_ms: Math.max(0, answeredAt[q.id] ?? 0),
        })),
      });
      result = { ...r, elapsed_ms: spent };
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  function verdict(qid) {
    return result?.answers.find((a) => a.question_id === qid) ?? null;
  }

  // Tô đúng/sai các phương án của một câu sau khi chấm.
  function marksOf(q) {
    const v = verdict(q.id);
    return v ? markChoices(q.options, { correct: v.correct, expected: v.expected, given: choices[q.id] }) : { marks: [], missing: '' };
  }

  function lookup(s, w) {
    if (locked) return;
    picked = picked && picked.s === s && picked.w === w ? null : { s, w };
  }

  // Phím 1–9 trả lời câu đầu tiên chưa chọn. Chọn đủ thì Enter / Space nộp bài; đã chấm thì sang bài tiếp.
  const activeQ = $derived(passage && !result ? (passage.questions.find((q) => choices[q.id] === undefined) ?? null) : null);
  function onKey(e) {
    if (!passage) return;
    if (e.key === 'Escape' && picked) {
      picked = null;
      return;
    }
    const act = answerKeyAction(e, {
      count: activeQ?.options.length ?? 0,
      answered: !!result || complete,
      busy,
      blocked: !!document.getElementById('more-sheet'),
    });
    if (!act) return;
    e.preventDefault();
    if (act.type === 'choose') pick(activeQ.id, activeQ.options[act.index]);
    else if (result) load();
    else submit();
  }

  const modeOptions = MODES.map(([value, label]) => ({ value, label }));
</script>

<div class="page-head">
  <div>
    <h1>Đọc hiểu</h1>
    <p>Đọc một đoạn ngắn rồi trả lời vài câu hỏi. Kết quả vào hồ sơ kỹ năng, không tạo thẻ ôn.</p>
  </div>
</div>

<svelte:window onkeydown={onKey} />

{#if error}<p class="error reveal">{error}</p>{/if}

{#if !next && !error}
  <!-- Khung chờ đúng dáng bài đọc: đoạn văn rồi các câu hỏi. -->
  <div class="stack-lg" role="status" aria-label="Đang tải bài đọc">
    <div class="card raised">
      <div class="skeleton sk-title"></div>
      <div class="skeleton sk-line"></div>
      <div class="skeleton sk-line"></div>
      <div class="skeleton sk-line" style="width: 80%"></div>
      <div class="skeleton sk-line" style="width: 60%"></div>
    </div>
    <div class="card">
      <div class="skeleton sk-line" style="width: 70%"></div>
      <div class="skeleton" style="height: 52px; margin-top: 10px"></div>
      <div class="skeleton" style="height: 52px; margin-top: 8px"></div>
    </div>
  </div>
{/if}

{#if next && !passage}
  {#if next.status === 'pending'}
    <div class="card empty reveal">
      <div class="empty-icon" aria-hidden="true">{next.ai_enabled ? '…' : '!'}</div>
      {#if next.ai_enabled}
        <h2>{brand.features.coach} đang soạn bài đọc</h2>
        <p>Chờ một chút, bài sẽ tự hiện ra khi soạn xong.</p>
        <div class="skeleton wait-bar"></div>
      {:else}
        <h2>Chưa nối codex-server</h2>
        <p>Bài đọc mới sẽ được soạn khi nối. Bài đã soạn trước vẫn làm được.</p>
      {/if}
    </div>
  {:else}
    <div class="card empty reveal">
      <div class="empty-icon" aria-hidden="true">📖</div>
      <h2>Chưa có chất liệu cho bài đọc</h2>
      <p>Học vài từ hoặc mẫu ngữ pháp, hoặc nhập một tài liệu, rồi quay lại đây.</p>
      <div class="actions">
        <a class="btn primary" href="#/lessons">Mở Bài học</a>
        <a class="btn" href="#/documents">Nhập tài liệu</a>
      </div>
    </div>
  {/if}
{/if}

{#if passage}
  {#key passage.id}
    <div class="stack-lg">
      <div class="toolbar reveal">
        <Segmented options={modeOptions} value={mode} onchange={setMode} label="Chế độ đọc" minItem={96} />
        {#if mode === 'exam'}
          <span class="clock" class:done={!!result} role="timer" aria-label="Thời gian làm bài">⏱ {formatClock(elapsed)}</span>
        {:else if studio}
          <button class="btn soft sm" type="button" aria-pressed={furigana} onclick={toggleFurigana}>
            {furigana ? 'Ẩn furigana' : 'Hiện furigana'}
          </button>
        {/if}
      </div>
      {#if locked}
        <p class="small muted lock-note">Luyện thi: không furigana, không tra từ, không bản dịch. Nộp bài xong được xem lại đầy đủ.</p>
      {/if}

      <article class="card raised passage reveal">
        <p class="eyebrow">Đoạn văn</p>
        <h2 class="ja">{passage.title}</h2>
        {#if passage.document}
          <p class="small muted">
            Trích từ tài liệu <a href={href('document', passage.document.id)}>{passage.document.title}</a>
          </p>
        {:else}
          <p class="small muted">Đoạn văn dùng từ và mẫu sếp đang học.</p>
        {/if}

        {#if studio}
          <div class="text ja" class:furi={showFuri} lang="ja">
            {#each sentences as s, si (si)}
              {@const ev = evMap.get(si)}
              <span class="sent" class:ev={!!ev} id="sent-{si}">
                {#if ev}<span class="ev-tag" lang="vi">Câu hỏi {ev.join(', ')}</span>{/if}
                {#each sentenceSegments(s, locked ? [] : passage.grammar) as seg, k (k)}
                  {#if seg.word !== undefined && !locked}
                    {@const w = s.words[seg.word]}
                    <button
                      type="button"
                      class="word {w.mark}"
                      class:gram={!!seg.gram}
                      class:on={picked?.s === si && picked?.w === seg.word}
                      aria-label="Tra {w.surface}"
                      onclick={() => lookup(si, seg.word)}
                    >{#each showFuri ? wordRuby(w.surface, w.reading) : [{ text: seg.text }] as r, ri (ri)}{#if r.rt}<ruby>{r.text}<rt>{r.rt}</rt></ruby>{:else}{r.text}{/if}{/each}</button>
                  {:else}
                    <span class:gram={!!seg.gram} class={seg.gram?.mark ?? ''}>{seg.text}</span>
                  {/if}
                {/each}
                {#if !locked}
                  <button
                    type="button"
                    class="vi-btn"
                    lang="vi"
                    aria-expanded={openVi.has(si)}
                    aria-label="Dịch câu {si + 1}"
                    onclick={() => toggleVi(si)}
                  >{openVi.has(si) ? 'Ẩn' : 'Dịch'}</button>
                {/if}
                {#if openVi.has(si) && !locked}<span class="vi-line" lang="vi">{s.vi}</span>{/if}
              </span>
            {/each}
          </div>
        {:else}
          <p class="ja text plain">{passage.body}</p>
        {/if}

        {#if pickedWord}
          <div class="lookup" role="status" aria-live="polite">
            <div class="lk-head">
              <span class="ja lk-word">{#each wordRuby(pickedWord.surface, pickedWord.reading) as r, ri (ri)}{#if r.rt}<ruby>{r.text}<rt>{r.rt}</rt></ruby>{:else}{r.text}{/if}{/each}</span>
              {#if markLabel(pickedWord.mark)}<span class="badge" class:ok={pickedWord.mark === 'learned'}>{markLabel(pickedWord.mark)}</span>{/if}
              <button type="button" class="lk-close" aria-label="Đóng" onclick={() => (picked = null)}>×</button>
            </div>
            {#if pickedWord.base && pickedWord.base !== pickedWord.surface}
              <p class="small muted">Dạng từ điển: <span class="ja">{pickedWord.base}</span>{#if pickedWord.base_reading && pickedWord.base_reading !== pickedWord.base}{' '}(<span class="ja">{pickedWord.base_reading}</span>){/if}</p>
            {:else if pickedWord.base_reading && pickedWord.base_reading !== pickedWord.surface}
              <p class="small muted">Cách đọc: <span class="ja">{pickedWord.base_reading}</span></p>
            {/if}
            {#if pickedWord.meaning}
              <p class="lk-mean">{pickedWord.meaning}{#if !pickedWord.meaning_vi}<span class="faint small"> · nghĩa tiếng Anh tạm</span>{/if}</p>
            {:else}
              <p class="small muted">Từ này chưa có trong kho của Lingora.</p>
            {/if}
          </div>
        {/if}

        {#if studio && !locked && passage.grammar?.length}
          <div class="gram-list">
            <span class="small muted">Mẫu ngữ pháp trong bài:</span>
            {#each passage.grammar as g (g.id)}
              <a class="chip" href={href('grammar', g.id)}><span class="ja">{patternName(g.pattern, g.label_vi)}</span>{#if markLabel(g.mark)}<span class="faint"> · {markLabel(g.mark)}</span>{/if}</a>
            {/each}
          </div>
        {/if}
      </article>

      <ol class="questions">
        {#each passage.questions as q, n (q.id)}
          {@const v = verdict(q.id)}
          {@const m = marksOf(q)}
          {@const evi = evidenceOf(result, q.id)}
          <li class="card question reveal" class:active={activeQ?.id === q.id} style="--i: {n + 1}">
            <div class="qhead">
              <span class="qno" aria-hidden="true">{n + 1}</span>
              <div>
                <p class="ja stem">{q.stem}</p>
                {#if q.hint_vi && !locked}<p class="small muted">{q.hint_vi}</p>{/if}
              </div>
            </div>
            <div class="options">
              {#each q.options as opt, i (opt)}
                <AnswerOption
                  ja
                  selected={!result && choices[q.id] === opt}
                  right={m.marks[i] === 'right'}
                  wrong={m.marks[i] === 'wrong'}
                  dim={m.marks[i] === 'dim'}
                  disabled={!!result}
                  hotkey={activeQ?.id === q.id ? hotkeyLabel(i) : ''}
                  onclick={() => pick(q.id, opt)}
                >
                  {plainQuotes(opt)}
                </AnswerOption>
              {/each}
            </div>
            {#if v}
              {#if v.correct}
                <ResultBanner ok title="Đúng rồi." />
              {:else}
                <!-- Phương án đúng đã được tô ✓ nên chỉ một dòng; không phương án nào khớp thì nhắc đáp án. -->
                {#if m.missing}
                  <ResultBanner title="Chưa đúng. Đáp án:"><span class="ja">{m.missing}</span></ResultBanner>
                {:else}
                  <ResultBanner title="Chưa đúng." />
                {/if}
              {/if}
              {#if evi !== null && sentences?.[evi]}
                <a class="evidence" href="#/reading" onclick={(e) => { e.preventDefault(); document.getElementById(`sent-${evi}`)?.scrollIntoView({ behavior: 'smooth', block: 'center' }); }}>
                  <span class="small muted">Dẫn chứng, câu {evi + 1}:</span>
                  <span class="ja">{sentences[evi].ja}</span>
                </a>
              {/if}
            {/if}
          </li>
        {/each}
      </ol>

      {#if result}
        <section class="card raised score reveal">
          <div class="score-no" class:perfect={result.correct === result.total}>
            <span class="num-xl">{result.correct}/{result.total}</span>
          </div>
          <div>
            <h2>Đúng {result.correct}/{result.total} câu</h2>
            {#if mode === 'exam'}<p class="small muted">Thời gian: {formatClock(result.elapsed_ms)}</p>{/if}
            {#if result.translation_vi}
              <details>
                <summary>Bản dịch tiếng Việt</summary>
                <p class="translation">{result.translation_vi}</p>
              </details>
            {/if}
          </div>
        </section>
        <button class="btn primary lg block" type="button" onclick={load}>Bài tiếp <kbd class="onprimary">Enter</kbd></button>
      {:else}
        <div class="submit">
          <p class="small muted">Đã chọn {answeredCount}/{passage.questions.length} câu</p>
          <button bind:this={submitBtn} class="btn primary lg block" type="button" disabled={!complete || busy} onclick={submit}>
            {busy ? 'Đang chấm…' : 'Nộp bài'}
            {#if complete && !busy}<kbd class="onprimary">Enter</kbd>{/if}
          </button>
        </div>
      {/if}
    </div>
  {/key}
{/if}

<style>
  .toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }
  .clock {
    font-variant-numeric: tabular-nums;
    font-weight: 700;
    color: var(--theme-ink);
    padding: 6px 12px;
    border-radius: 999px;
    background: var(--theme-soft);
  }
  .clock.done {
    color: var(--muted);
    background: var(--line);
  }
  .lock-note {
    margin: -8px 0 0;
  }
  .passage h2 {
    margin: 0 0 4px;
    font-size: var(--fs-xl);
  }
  .text {
    margin: 14px 0 0;
    padding-top: 14px;
    border-top: 1px solid var(--line);
    font-size: 1.2rem;
    line-height: 2;
  }
  .text.plain {
    white-space: pre-wrap;
  }
  .text.furi {
    line-height: 2.5;
  }
  .sent {
    border-radius: 6px;
    transition: background var(--dur, 0.2s);
  }
  .sent.ev {
    background: color-mix(in srgb, var(--warn) 16%, transparent);
    box-shadow: 0 0 0 2px color-mix(in srgb, var(--warn) 16%, transparent);
  }
  .ev-tag {
    display: inline-block;
    margin-right: 4px;
    padding: 0 6px;
    border-radius: 6px;
    background: var(--warn-soft);
    color: var(--warn);
    font-size: var(--fs-xs);
    font-weight: 700;
    line-height: 1.6;
    vertical-align: 0.15em;
  }
  ruby rt {
    font-size: 0.5em;
    color: var(--muted);
  }
  .word {
    all: unset;
    cursor: pointer;
    border-radius: 4px;
    border-bottom: 1px dotted color-mix(in srgb, var(--muted) 45%, transparent);
  }
  .word:hover,
  .word:focus-visible {
    background: var(--theme-soft);
  }
  .word:focus-visible {
    outline: 2px solid var(--theme);
  }
  .word.on {
    background: var(--theme-soft);
    color: var(--theme-ink);
  }
  .word.learned {
    color: var(--theme-ink);
    border-bottom: 2px solid color-mix(in srgb, var(--theme) 45%, transparent);
  }
  .word.focus {
    color: var(--theme-ink);
    background: color-mix(in srgb, var(--theme) 12%, transparent);
    border-bottom: 2px solid var(--theme);
  }
  .gram {
    text-decoration: underline wavy color-mix(in srgb, var(--warn) 70%, transparent);
    text-underline-offset: 6px;
  }
  .vi-btn {
    all: unset;
    cursor: pointer;
    margin: 0 4px;
    padding: 0 6px;
    border-radius: 6px;
    font-size: var(--fs-xs);
    font-weight: 600;
    line-height: 1.6;
    color: var(--theme);
    background: var(--theme-soft);
    vertical-align: 0.2em;
  }
  .vi-btn:focus-visible {
    outline: 2px solid var(--theme);
  }
  .vi-line {
    display: block;
    margin: 2px 0 8px;
    padding-left: 10px;
    border-left: 3px solid var(--theme-soft);
    font-size: var(--fs-sm);
    line-height: 1.5;
    color: var(--muted);
  }
  .lookup {
    margin-top: 14px;
    padding: 12px 14px;
    border-radius: var(--radius);
    background: var(--theme-soft);
    display: grid;
    gap: 4px;
  }
  .lookup p {
    margin: 0;
  }
  .lk-head {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .lk-word {
    font-size: 1.4rem;
    font-weight: 700;
    line-height: 2;
  }
  .lk-close {
    all: unset;
    cursor: pointer;
    margin-left: auto;
    width: 32px;
    height: 32px;
    display: grid;
    place-items: center;
    border-radius: 50%;
    font-size: 1.3rem;
    color: var(--muted);
  }
  .lk-close:focus-visible {
    outline: 2px solid var(--theme);
  }
  .lk-mean {
    font-weight: 600;
  }
  .gram-list {
    margin-top: 14px;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }
  .chip {
    padding: 2px 10px;
    border-radius: 999px;
    border: 1px solid var(--line);
    font-size: var(--fs-sm);
    text-decoration: none;
    color: inherit;
  }
  .questions {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 14px;
  }
  .question {
    display: grid;
    gap: 12px;
  }
  .qhead {
    display: flex;
    gap: 12px;
    align-items: flex-start;
  }
  .qhead p {
    margin: 0;
  }
  .qno {
    flex: none;
    display: grid;
    place-items: center;
    width: 28px;
    height: 28px;
    border-radius: 50%;
    background: var(--theme-soft);
    color: var(--theme-ink);
    font-size: var(--fs-sm);
    font-weight: 700;
  }
  .stem {
    font-size: 1.15rem;
    font-weight: 600;
    line-height: 1.5;
  }
  .options {
    display: grid;
    gap: 8px;
  }
  .evidence {
    display: grid;
    gap: 2px;
    padding: 8px 12px;
    border-left: 3px solid var(--warn);
    border-radius: 6px;
    background: var(--warn-soft);
    color: inherit;
    text-decoration: none;
  }
  .score {
    display: flex;
    align-items: center;
    gap: 18px;
  }
  .score h2 {
    margin: 0 0 4px;
  }
  .score-no {
    flex: none;
    display: grid;
    place-items: center;
    min-width: 92px;
    height: 76px;
    padding: 0 14px;
    border-radius: var(--radius);
    background: var(--warn-soft);
    color: var(--warn);
    animation: lg-scale-in var(--dur-slow) var(--ease-spring) backwards;
  }
  .score-no.perfect {
    background: var(--theme-soft);
    color: var(--theme-ink);
  }
  .translation {
    margin: 8px 0 0;
    color: var(--muted);
  }
  summary {
    cursor: pointer;
    min-height: 44px;
    display: flex;
    align-items: center;
    color: var(--theme);
    font-weight: 600;
  }
  .submit {
    display: grid;
    gap: 8px;
    text-align: center;
  }
  .submit p {
    margin: 0;
  }
  /* Câu đang nhận phím 1–9 (câu đầu tiên chưa chọn): viền nhẹ màu chủ đạo, chỉ trên máy có bàn phím. */
  @media (hover: hover) and (pointer: fine) and (min-width: 768px) {
    .question.active {
      box-shadow: 0 0 0 2px color-mix(in srgb, var(--theme) 30%, transparent), var(--shadow);
    }
  }
  kbd {
    display: none;
    min-width: 1.7em;
    margin-left: 4px;
    padding: 0 6px;
    border: 1px solid rgba(255, 255, 255, 0.55);
    border-bottom-width: 2px;
    border-radius: 6px;
    font: inherit;
    font-size: var(--fs-xs);
    font-weight: 600;
    line-height: 1.5;
    opacity: 0.85;
  }
  @media (hover: hover) and (pointer: fine) and (min-width: 768px) {
    kbd {
      display: inline-block;
    }
  }
  .wait-bar {
    width: 180px;
    height: 8px;
    margin-top: 8px;
    border-radius: 999px;
  }
  @media (max-width: 767.98px) {
    /* Đoạn văn dài hơn một màn: ô tra từ nằm dưới đoạn văn sẽ khuất, nên trên điện thoại nó nổi ngay dưới thanh trên cùng. */
    .lookup {
      position: fixed;
      top: calc(var(--topbar-h) + 8px);
      left: 12px;
      right: 12px;
      z-index: 5;
      margin: 0;
      background: color-mix(in srgb, var(--theme-soft) 55%, var(--card));
      box-shadow: var(--shadow);
    }
    .submit {
      position: sticky;
      bottom: calc(var(--tabbar-space) + 8px);
      z-index: 2;
      padding: 10px 0 2px;
      background: linear-gradient(to top, var(--bg) 78%, transparent);
    }
  }
</style>

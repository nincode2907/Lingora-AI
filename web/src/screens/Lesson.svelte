<script>
  /**
   * Xem một bài: nghĩa tiếng Việt, âm Hán Việt, cảnh báo, câu ví dụ và kanji của các từ; sửa tay ngay
   * tại chỗ (bản sửa tay luôn thắng khi soạn lại); «Thêm vào lịch ôn»; «Soạn lại».
   */
  import { backTo } from '../back-nav.js';
  import { patternName } from '../grammar-view.js';
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import { href } from '../router.js';
  import EditableField from '../components/EditableField.svelte';
  import OriginBadge from '../components/OriginBadge.svelte';
  import SourceDocs from '../components/SourceDocs.svelte';

  let { id } = $props();

  // Mở lại bài đã xem thì hiện ngay bản lần trước, rồi tải bản mới.
  // svelte-ignore state_referenced_locally
  const cached = peek(`/lessons/${id}`);
  const fromCache = !!cached;

  let data = $state(cached ?? null);
  let error = $state('');
  let notice = $state('');
  let busy = $state(false);

  const JOB_LABEL = {
    pending: 'đang chờ soạn',
    running: 'đang soạn',
    done: 'đã soạn',
    failed: 'soạn chưa được',
  };

  // Còn việc AI đang chờ hoặc đang chạy (và Lingora Coach đã kết nối) thì tải lại định kỳ để hiện kết quả
  // khi soạn xong; hết việc thì dừng.
  const POLL_MS = 5000;
  let timer = null;
  let closed = false;

  function pollWhileWaiting() {
    clearTimeout(timer);
    const waiting =
      data?.ai_enabled &&
      Object.values(data.jobs ?? {}).some((j) => j.status === 'pending' || j.status === 'running');
    if (waiting && !closed) timer = setTimeout(load, POLL_MS);
  }

  async function load() {
    try {
      data = await api.lesson(id);
    } catch (e) {
      error = e.message;
    }
    pollWhileWaiting();
  }

  async function act(fn, done) {
    busy = true;
    error = '';
    notice = '';
    try {
      const out = await fn();
      notice = done(out);
      await load();
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  const schedule = () =>
    act(
      () => api.scheduleLesson(id),
      (o) =>
        data?.item_kind === 'grammar'
          ? `Đã thêm ${o.words} mẫu vào lịch ôn (${o.new_cards} thẻ mới).` +
            (o.missing_prerequisites?.length
              ? ` Lưu ý: ${o.missing_prerequisites.join(', ')} còn thiếu mẫu cần biết trước chưa vững.`
              : '')
          : `Đã thêm ${o.words} từ vào lịch ôn (${o.new_cards} thẻ mới${o.kanji_cards ? `, ${o.kanji_cards} thẻ kanji` : ''}).`,
    );
  const regenerate = () =>
    act(
      () => api.regenerateLesson(id),
      (o) => `Đã xếp ${o.queued} việc soạn lại; bản sếp đã sửa tay được giữ nguyên.`,
    );
  const regenerateItem = (itemId) =>
    act(
      () => api.regenerateItem(itemId),
      () => 'Đã xếp việc soạn lại; bản sếp đã sửa tay được giữ nguyên.',
    );
  const retry = (jobId) => act(() => api.retryJob(jobId), () => 'Đã đặt lại việc để chạy lại.');

  const job = (itemId) => data?.jobs?.[itemId] ?? null;
  // Kanji: âm Hán Việt rỗng kèm nguồn là «chữ không có âm Hán Việt»; rỗng không nguồn là chưa có.
  // Việc AI đã xong mà vẫn chưa có thì báo «thiếu âm Hán Việt» để bạn bổ sung.

  const isGrammar = $derived(data?.item_kind === 'grammar');
  const count = $derived(isGrammar ? (data?.grammar?.length ?? 0) : (data?.words?.length ?? 0));

  onMount(() => {
    load();
    return () => {
      closed = true;
      clearTimeout(timer);
    };
  });
</script>


{#snippet buttons()}
  <button class="btn primary" disabled={busy} onclick={schedule}>
    {data.scheduled_at ? 'Thêm lại vào lịch ôn' : 'Thêm vào lịch ôn'}
  </button>
  <button class="btn soft" disabled={busy} onclick={regenerate}><span>Soạn lại<span class="wide-only"> cả bài</span></span></button>
{/snippet}

<!-- Việc soạn lỗi: nói bằng lời thường kèm nút thử lại; thông báo lỗi gốc nằm trong «Chi tiết». -->
{#snippet failedBox(j)}
  {#if j?.status === 'failed'}
    <div class="error small failed">
      <span>{brand.features.coach} soạn chưa được phần này.</span>
      <button class="btn link" disabled={busy} onclick={() => retry(j.id)}>Thử lại</button>
      {#if j.error}
        <details class="why">
          <summary>Chi tiết lỗi</summary>
          <p>{j.error}</p>
        </details>
      {/if}
    </div>
  {/if}
{/snippet}

{#snippet jobBadge(j, extra = '')}
  <!-- Việc đã soạn xong thì không cần nhãn; chỉ hiện khi đang chờ, lỗi hoặc thiếu. -->
  {#if j && (j.status !== 'done' || extra)}
    <span
      class="badge"
      class:ok={j.status === 'done' && !extra}
      class:warn={j.status === 'pending' || j.status === 'running'}
      class:bad={j.status === 'failed' || !!extra}
    >
      {JOB_LABEL[j.status] ?? j.status}{extra}
    </span>
  {/if}
{/snippet}

<a class="back" href="#/lessons" onclick={(e) => backTo('#/lessons', e)}>
  <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m15 6-6 6 6 6" /></svg>
  Bài học
</a>

{#if error}<p class="error">{error}</p>{/if}

{#if !data && !error}
  <!-- Khung chờ: đầu bài + vài thẻ từ. -->
  <div aria-hidden="true">
    <div class="skeleton sk-eyebrow"></div>
    <div class="skeleton sk-h1"></div>
    <div class="skeleton sk-sub"></div>
    <div class="stack" style="margin-top: 24px">
      {#each [0, 1, 2] as n (n)}
        <div class="skeleton sk-word"></div>
      {/each}
    </div>
  </div>
{:else if data}
  <header class="hero" class:reveal={!fromCache}>
    <p class="eyebrow">
      {isGrammar ? 'Bài ngữ pháp' : 'Bài từ vựng'}{data.jlpt_level ? ` · N${data.jlpt_level}` : ''}
    </p>
    <h1>{data.title}</h1>
    <p class="sub">
      <span>{count} {isGrammar ? 'mẫu' : 'từ'}{data.kanji.length ? ` · ${data.kanji.length} kanji` : ''}</span>
      {#if data.scheduled_at}
        <span class="badge ok">Đã vào lịch ôn</span>
      {:else}
        <span class="badge">Chưa vào lịch ôn</span>
      {/if}
    </p>
    <div class="hero-actions wide-only">{@render buttons()}</div>
    {#if notice}<p class="msg wide-only" role="status">{notice}</p>{/if}
  </header>

  {#if !data.ai_enabled}
    <p class="status">
      <i class="dot" aria-hidden="true"></i>
      <span>{brand.features.coach} chưa kết nối: nội dung do Coach soạn sẽ hiện khi kết nối. Bài vẫn thêm vào lịch ôn được. <a href="#/ai-admin">Kiểm tra kết nối</a></span>
    </p>
  {/if}

  {#if (data.grammar ?? []).length}
    <div class="section-head"><h2>Mẫu ngữ pháp</h2><span class="muted small">{data.grammar.length} mẫu</span></div>
    <div class="stack">
      {#each data.grammar as g, i (g.id)}
        {@const j = job(g.id)}
        <section class="card word" class:reveal={!fromCache} style="--i: {Math.min(i, 8)}">
          <div class="word-head">
            <div class="title-row">
              <a class="ja written pattern" href={href('grammar', String(g.id))}>{patternName(g.pattern, g.label_vi)}</a>
              {#if g.level}<span class="badge ok">N{g.level}</span>{/if}
            </div>
            {@render jobBadge(j)}
          </div>
          {@render failedBox(j)}
          <p class="gloss">
            {#if g.meanings_vi?.value?.length}
              {g.meanings_vi.value.join('; ')} <OriginBadge origin={g.meanings_vi.origin} />
            {:else if g.meaning_en}
              {g.meaning_en} <span class="muted small">(tiếng Anh, tạm)</span>
            {/if}
          </p>
          <EditableField
            itemId={g.id}
            field="explanation_vi"
            label="Giải thích"
            multiline
            value={g.explanation_vi?.value ?? ''}
            origin={g.explanation_vi?.origin ?? ''}
            aiLabel="AI soạn"
            placeholder="Chưa có giải thích (AI soạn ở nền, hoặc tự viết)"
          />
          <div class="foot">
            <a class="btn soft sm" href={href('grammar', String(g.id))}>Xem mẫu và bài tập</a>
            <button class="btn link" disabled={busy} onclick={() => regenerateItem(g.id)}>Soạn lại</button>
          </div>
        </section>
      {/each}
    </div>
  {/if}

  {#if data.words.length}
    <div class="section-head"><h2>Từ vựng</h2><span class="muted small">{data.words.length} từ</span></div>
    <div class="stack">
      {#each data.words as w, i (w.id)}
        {@const j = job(w.id)}
        <section class="card word" class:reveal={!fromCache} style="--i: {Math.min(i, 8)}">
          <div class="word-head">
            <div class="title-row">
              <span class="ja written">{w.written}</span>
              {#if w.written !== w.reading}<span class="ja reading">【{w.reading}】</span>{/if}
              {#if w.jlpt_level}<span class="badge ok">N{w.jlpt_level}</span>{/if}
            </div>
            {@render jobBadge(j)}
          </div>
          {@render failedBox(j)}

          <EditableField
            itemId={w.id}
            field="meanings_vi"
            label="Nghĩa tiếng Việt"
            list
            value={w.meanings_vi?.value ?? []}
            origin={w.meanings_vi?.origin ?? ''}
            placeholder="Chưa có (đang chờ soạn)"
          />
          {#if w.kanji.length}
            <EditableField
              itemId={w.id}
              field="han_viet"
              label="Âm Hán Việt"
              value={w.han_viet?.value ?? ''}
              origin={w.han_viet?.origin ?? ''}
            />
          {/if}

          {#if w.examples.length}
            <div class="ex-head"><span>Câu ví dụ</span> <OriginBadge origin="ai" /></div>
            <div class="examples">
              {#each w.examples as ex (ex.id)}
                <div class="panel example">
                  <div class="ja sentence">
                    {#each ex.tokens as t, ti (ti)}
                      {#if t.item_id && t.item_id !== w.id}
                        <span class="linked" title={`${t.base}【${t.reading}】 có trong kho`}>{t.surface}</span>
                      {:else if t.item_id === w.id}
                        <strong>{t.surface}</strong>
                      {:else}
                        <span class:unknown={t.content}>{t.surface}</span>
                      {/if}
                    {:else}
                      {ex.text}
                    {/each}
                  </div>
                  {#if ex.reading}<div class="ja muted small">{ex.reading}</div>{/if}
                  <EditableField
                    itemId={ex.id}
                    field="translation_vi"
                    value={ex.translation_vi?.value ?? ''}
                    origin={ex.translation_vi?.origin ?? ''}
                  />
                  {#if ex.unmatched.length}
                    <p class="review small">
                      Cần sếp duyệt: <span class="ja">{ex.unmatched.join('、')}</span> chưa có trong kho từ.
                    </p>
                  {/if}
                </div>
              {/each}
            </div>
          {/if}

          <!-- Phần phụ gọn lại; có cảnh báo Hán Việt thì mở sẵn. -->
          <details class="more" open={!!w.han_viet_warning?.value}>
            <summary>Thêm: cảnh báo Hán Việt, tiếng Anh, nguồn</summary>
            <div class="more-body">
              {#if w.kanji.length}
                <EditableField
                  itemId={w.id}
                  field="han_viet_warning"
                  label="Cảnh báo âm Hán Việt dễ hiểu sai"
                  multiline
                  value={w.han_viet_warning?.value ?? ''}
                  origin={w.han_viet_warning?.origin ?? ''}
                  placeholder="Không có cảnh báo"
                />
              {/if}
              <div class="small muted">
                Tiếng Anh (JMdict): {w.meanings.length ? w.meanings.join('; ') : 'chưa có'}
              </div>
              <SourceDocs documents={w.documents ?? []} />
            </div>
          </details>
          <div class="foot">
            <button class="btn link" disabled={busy} onclick={() => regenerateItem(w.id)}>Soạn lại từ này</button>
          </div>
        </section>
      {/each}
    </div>
  {/if}

  {#if data.kanji.length}
    <div class="section-head"><h2>Kanji trong bài</h2><span class="muted small">{data.kanji.length} chữ</span></div>
    <div class="stack">
      {#each data.kanji as k, i (k.id)}
        {@const j = job(k.id)}
        {@const hvMissing = j?.status === 'done' && !k.han_viet.length && !k.han_viet_origin}
        <section class="card word" class:reveal={!fromCache} style="--i: {Math.min(i, 8)}">
          <div class="kanji-head">
            <a class="ja literal" href={href('kanji', k.literal)} aria-label={`Xem chữ ${k.literal}`}>{k.literal}</a>
            <div class="grow">
              <EditableField
                itemId={k.id}
                field="han_viet"
                label="Âm Hán Việt"
                list
                value={k.han_viet}
                origin={k.han_viet_origin ?? ''}
                aiLabel="AI điền"
                sourceLabel="Unihan"
                placeholder={k.han_viet_origin ? 'Không có âm Hán Việt' : 'Chưa có, cần bổ sung'}
                onsaved={(v) => {
                  // Nhãn “thiếu âm Hán Việt” đọc từ `k`: cập nhật cùng giá trị vừa lưu.
                  k.han_viet = v;
                  k.han_viet_origin = 'manual';
                }}
              />
            </div>
            {@render jobBadge(j, hvMissing ? ', thiếu âm Hán Việt' : '')}
          </div>
          <EditableField
            itemId={k.id}
            field="meanings_vi"
            label="Nghĩa tiếng Việt"
            list
            value={k.meanings_vi?.value ?? []}
            origin={k.meanings_vi?.origin ?? ''}
            placeholder="Chưa có (đang chờ soạn)"
          />
          <details class="more">
            <summary>Thêm: mẹo nhớ, tiếng Anh</summary>
            <div class="more-body">
              {#if k.meanings.length}<div class="small muted">Tiếng Anh (KANJIDIC2): {k.meanings.join('; ')}</div>{/if}
              <EditableField
                itemId={k.id}
                field="mnemonic"
                label={k.mnemonic?.origin === 'manual'
                  ? 'Mẹo nhớ'
                  : `Mẹo nhớ do ${brand.features.coach} nghĩ ra, không phải nguồn gốc thật của chữ`}
                multiline
                value={k.mnemonic?.value ?? ''}
                origin={k.mnemonic?.origin ?? ''}
              />
            </div>
          </details>
          {@render failedBox(j)}
        </section>
      {/each}
    </div>
  {/if}

  <!-- Điện thoại: thanh hành động dính ngay trên thanh tab, kèm thông báo kết quả. -->
  <div class="bar narrow-only">
    {#if notice}<p class="bar-msg" role="status">{notice}</p>{/if}
    <div class="bar-btns">{@render buttons()}</div>
  </div>
{/if}

<style>
  .back {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    min-height: 44px;
    margin: -8px 0 4px -6px;
    padding: 0 10px 0 4px;
    border-radius: 10px;
    color: var(--muted);
    font-weight: 600;
    text-decoration: none;
    transition: color var(--dur-fast);
  }
  @media (hover: hover) {
    .back:hover {
      color: var(--theme);
    }
  }

  /* Đầu bài */
  .hero {
    margin-bottom: 8px;
  }
  .hero h1 {
    margin: 0;
    font-size: var(--fs-2xl);
    letter-spacing: -0.02em;
  }
  .hero .eyebrow {
    margin-bottom: 2px;
  }
  .sub {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 10px;
    margin: 6px 0 0;
    color: var(--muted);
    font-size: var(--fs-sm);
  }
  .hero-actions {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    margin-top: 16px;
  }
  .failed {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 2px 8px;
  }
  .why {
    flex-basis: 100%;
  }
  .why summary {
    min-height: 32px;
    display: flex;
    align-items: center;
    cursor: pointer;
    font-weight: 600;
  }
  .why p {
    margin: 4px 0 0;
    font-size: var(--fs-xs);
    overflow-wrap: anywhere;
  }
  .msg {
    margin: 12px 0 0;
    padding: 10px 14px;
    border-radius: var(--radius-sm);
    background: var(--theme-soft);
    color: var(--theme-ink);
  }
  .status {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    margin: 12px 0 0;
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .status .dot {
    flex: none;
    width: 8px;
    height: 8px;
    margin-top: 7px;
    border-radius: 50%;
    background: var(--warn);
  }

  /* Khung chờ */
  .sk-eyebrow {
    width: 90px;
    height: 12px;
    margin-top: 8px;
  }
  .sk-h1 {
    width: 62%;
    height: 32px;
    margin: 10px 0;
  }
  .sk-sub {
    width: 40%;
    height: 14px;
  }
  .sk-word {
    height: 210px;
    border-radius: var(--radius);
  }

  /* Hiện/ẩn theo cỡ màn: nút ở đầu bài (laptop) hoặc thanh dính (điện thoại). */
  .narrow-only {
    display: none;
  }
  @media (max-width: 767.98px) {
    .wide-only {
      display: none;
    }
    .narrow-only {
      display: block;
    }
  }

  .bar {
    position: sticky;
    bottom: var(--tabbar-space, 0px);
    z-index: 5;
    margin: 20px -16px -40px;
    padding: 10px 16px;
    background: color-mix(in srgb, var(--card) 88%, transparent);
    backdrop-filter: blur(14px);
    -webkit-backdrop-filter: blur(14px);
    border-top: 1px solid var(--line);
  }
  .bar-msg {
    margin: 0 0 8px;
    font-size: var(--fs-sm);
    color: var(--theme-ink);
  }
  .bar-btns {
    display: flex;
    gap: 8px;
  }
  .bar-btns :global(.btn.primary) {
    flex: 2;
  }
  .bar-btns :global(.btn.soft) {
    flex: 1;
  }

  /* Thẻ từ */
  .word {
    display: grid;
    gap: 12px;
  }
  .word-head,
  .kanji-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 10px;
  }
  .title-row {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 4px 10px;
  }
  .written {
    font-size: 1.9rem;
    font-weight: 700;
    line-height: 1.25;
    letter-spacing: -0.01em;
  }
  .pattern {
    color: var(--theme-ink);
    text-decoration: none;
    font-size: 1.6rem;
  }
  .pattern:active {
    opacity: 0.7;
  }
  .reading {
    font-size: var(--fs-lg);
    color: var(--muted);
  }
  .gloss {
    margin: 0;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  .literal {
    flex: none;
    display: grid;
    place-items: center;
    width: 64px;
    height: 64px;
    border-radius: 16px;
    background: var(--theme-soft);
    color: var(--text);
    font-size: 2.5rem;
    line-height: 1;
    text-decoration: none;
    transition: transform var(--dur-fast) var(--ease);
  }
  .literal:active {
    transform: scale(0.94);
  }
  .ex-head {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-bottom: -4px;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--muted);
  }
  .examples {
    display: grid;
    gap: 8px;
  }
  .example {
    display: grid;
    gap: 4px;
  }
  .sentence {
    font-size: 1.2rem;
    line-height: 1.6;
  }
  .linked {
    text-decoration: underline dotted var(--theme);
    text-underline-offset: 5px;
  }
  .unknown {
    text-decoration: underline wavy #d4a017;
    text-underline-offset: 5px;
  }
  .review {
    margin: 0;
    color: var(--warn);
  }

  /* Phần phụ thu gọn */
  .more {
    border-top: 1px solid var(--line);
    padding-top: 2px;
  }
  .more summary {
    display: flex;
    align-items: center;
    min-height: 44px;
    color: var(--muted);
    font-size: var(--fs-sm);
    font-weight: 600;
    cursor: pointer;
  }
  .more-body {
    display: grid;
    gap: 10px;
    padding: 2px 0 6px;
  }
  .foot {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 4px 8px;
  }
  .foot:has(> :only-child) {
    justify-content: flex-end;
  }
</style>

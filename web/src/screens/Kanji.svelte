<script>
  import { onMount } from 'svelte';
  import { flashFresh, onAiDone } from '../ai-watch.js';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import { href } from '../router.js';
  import EditableField from '../components/EditableField.svelte';
  import { wordMeaning, freqText } from '../kanji-view.js';

  let { ch } = $props();

  // Mở lại chữ đã xem thì hiện ngay bản lần trước, rồi tải bản mới.
  // svelte-ignore state_referenced_locally
  const cached = peek(`/kanji/${encodeURIComponent(ch)}`);
  const fromCache = !!cached;

  let data = $state(cached ?? null);
  let error = $state('');
  let notice = $state('');
  let busy = $state(false);

  async function load() {
    try {
      data = await api.kanji(ch);
    } catch (e) {
      error = e.message;
    }
  }

  async function practice() {
    busy = true;
    error = '';
    try {
      const out = await api.practiceKanji(ch);
      notice = out.created ? 'Đã thêm chữ này vào lịch ôn.' : 'Chữ này đã ở lịch ôn.';
      await load();
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  async function regenerate() {
    busy = true;
    error = '';
    try {
      await api.regenerateItem(data.id);
      notice = `Đã nhờ ${brand.features.coach} soạn (chạy ở nền); bản sếp đã sửa tay được giữ nguyên.`;
      await load();
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  function formatDue(iso) {
    const d = new Date(iso);
    if (d <= new Date()) return 'đến hạn ôn';
    return `ôn lại lúc ${d.toLocaleString('vi-VN', { hour: '2-digit', minute: '2-digit', day: '2-digit', month: '2-digit' })}`;
  }

  onMount(load);
  // Nghĩa tiếng Việt, mẹo nhớ vừa soạn xong ở nền: tải lại trang chữ, phần đổi nháy nhẹ.
  onMount(() =>
    onAiDone(async (d) => {
      if (!(d.kinds ?? []).some((k) => k === 'kanji_enrich' || k === 'word_enrich')) return;
      const before = JSON.stringify(data);
      await load();
      if (JSON.stringify(data) !== before) flashFresh();
    }),
  );

  // Nghĩa và âm Hán Việt của từng thành phần: lấy từ trang kanji của chính thành phần đó (chỉ đọc dữ liệu, không gọi AI).
  // Thành phần không phải chữ kanji (bộ nét như ⺌) thì không có trang riêng, chỉ hiện số chữ chứa nó.
  let wordsShown = $state(8);
  let partInfo = $state({});
  $effect(() => {
    const list = data?.components ?? [];
    let alive = true;
    Promise.allSettled(list.map((c) => api.kanji(c.ch))).then((res) => {
      if (!alive) return;
      const next = {};
      res.forEach((r, i) => {
        if (r.status === 'fulfilled') next[list[i].ch] = r.value;
      });
      partInfo = next;
    });
    return () => {
      alive = false;
    };
  });

  // Nghĩa ngắn để đặt dưới ô thành phần: ưu tiên tiếng Việt, rồi tới nghĩa tiếng Anh của KANJIDIC2.
  const shortMeaning = (k) => k?.meanings_vi?.value?.[0] ?? k?.meanings?.[0] ?? '';
  const viMeaning = $derived(data?.meanings_vi?.value ?? []);
  const freq = $derived(freqText(data?.freq));
  // Chữ chỉ có một thành phần là chính nó: đã là mảnh cơ bản, không tách nhỏ hơn.
  const atomic = $derived(!!data && data.components.length <= 1 && (data.components[0]?.ch ?? data.literal) === data.literal);

  // Không có lịch sử (mở thẳng đường dẫn) thì về danh sách bài.
  function back() {
    if (history.length > 1) history.back();
    else location.hash = '#/lessons';
  }

  const joyoLabel = (k) => {
    if (!k.grade) return 'Không thuộc jōyō';
    if (k.grade <= 6) return `Jōyō, lớp ${k.grade}`;
    if (k.grade === 8) return 'Jōyō (trung học)';
    return 'Jinmeiyō (tên người)';
  };
</script>

<button class="back" type="button" onclick={back}>
  <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m15 6-6 6 6 6" /></svg>
  Quay lại
</button>

{#if error && !data}
  <p class="error">{error}</p>
{:else if !data}
  <!-- Khung chờ: đầu chữ + hai khối nội dung. -->
  <div aria-hidden="true">
    <div class="skeleton sk-hero"></div>
    <div class="skeleton sk-block" style="margin-top: 16px"></div>
    <div class="skeleton sk-block" style="margin-top: 16px"></div>
  </div>
{:else}
  <header class="hero card raised" class:reveal={!fromCache}>
    <div class="hero-top">
      <span class="eyebrow">Kanji · {joyoLabel(data)}</span>
      {#if data.strokes}<span class="strokes">{data.strokes} nét</span>{/if}
    </div>
    <div class="glyph ja" aria-label={`Chữ ${data.literal}`}>{data.literal}</div>
    <div class="info">
      <p class="eyebrow hv-label">Âm Hán Việt</p>
      <div class="hanviet">
        <EditableField
          itemId={data.id}
          field="han_viet"
          list
          value={data.han_viet}
          origin={data.han_viet_origin ?? ''}
          aiLabel="AI điền"
          sourceLabel="Unihan"
          placeholder={data.han_viet_origin ? 'Chữ này không có âm Hán Việt' : 'Chưa có dữ liệu'}
        />
      </div>
      {#if viMeaning.length}
        <p class="mean-main">{viMeaning.join('; ')}</p>
      {:else if data.meanings.length}
        <p class="mean-main">{data.meanings.slice(0, 3).join('; ')}</p>
        <p class="mean-note">Nghĩa tiếng Anh từ KANJIDIC2; chưa có bản tiếng Việt, sếp có thể tự thêm ở mục “Nghĩa và cách nhớ”.</p>
      {/if}

      <div class="readings">
        <div class="rd">
          <span class="eyebrow">Âm On</span>
          <span class="ja rd-val">{data.on.length ? data.on.join('、') : '—'}</span>
        </div>
        <div class="rd">
          <span class="eyebrow">Âm Kun</span>
          <span class="ja rd-val">{data.kun.length ? data.kun.join('、') : '—'}</span>
        </div>
        {#if freq}
          <div class="rd" title={freq.note}>
            <span class="eyebrow">Tần suất</span>
            <span class="rd-val">{freq.value}</span>
            <span class="rd-note">chữ hay gặp trên báo</span>
          </div>
        {/if}
      </div>

      <div class="hero-actions">
        {#if data.card}
          <span class="badge ok">Đang trong lịch ôn</span>
          <span class="muted small">{formatDue(data.card.due)} · đã ôn {data.card.reps} lần</span>
        {:else}
          <button class="btn primary" disabled={busy} onclick={practice}>Luyện tập chữ này</button>
        {/if}
      </div>
    </div>
  </header>

  {#if notice}<p class="msg" role="status">{notice}</p>{/if}
  {#if error}<p class="error">{error}</p>{/if}

  <div class="layout-main-side body">
    <div class="stack-lg">
      <section class="card" class:reveal={!fromCache} style="--i: 1" aria-labelledby="k-build">
        <h2 id="k-build">Nhìn chữ, hiểu cấu tạo</h2>
        {#if data.components.length && !atomic}
          <p class="lead">
            <span class="ja">{data.literal}</span> ghép từ {data.components.length} thành phần. Nhận ra từng mảnh thì lần sau gặp chữ mới
            có chung mảnh, sếp đã đoán được một phần.
          </p>
          <div class="formula">
            <div class="res ja" aria-hidden="true">{data.literal}</div>
            <span class="op" aria-hidden="true">=</span>
            {#each data.components as c, i (c.ch)}
              {#if i > 0}<span class="op" aria-hidden="true">+</span>{/if}
              <a class="part" href={href('component', c.ch)}>
                <span class="pg ja">{c.ch}</span>
                {#if partInfo[c.ch]?.han_viet?.[0]}<span class="phv">{partInfo[c.ch].han_viet[0]}</span>{/if}
                <span class="pm" class:unknown={!shortMeaning(partInfo[c.ch])}>{shortMeaning(partInfo[c.ch]) || 'chưa có nghĩa riêng'}</span>
                <span class="pc">{c.kanji_count} chữ</span>
              </a>
            {/each}
          </div>
          <p class="src">Cấu tạo theo KRADFILE; nghĩa từng mảnh lấy từ trang kanji tương ứng.</p>
        {:else if data.components.length}
          <p class="lead">
            <span class="ja">{data.literal}</span> đã là một thành phần cơ bản, không tách nhỏ hơn trong dữ liệu KRADFILE.
          </p>
        {:else}
          <p class="muted small">Chưa có dữ liệu cấu tạo cho chữ này.</p>
        {/if}
        {#if data.as_component_count > 0}
          <a class="btn soft sm map" href={href('component', data.literal)}>
            Chữ <span class="ja">{data.literal}</span> có mặt trong {data.as_component_count} chữ khác: xem bản đồ
          </a>
        {/if}
      </section>

      {#if data.words.length}
        <section class="card" class:reveal={!fromCache} style="--i: 2" aria-labelledby="k-words">
          <div class="section-head tight">
            <h2 id="k-words">Học một chữ, hiểu nhiều từ</h2>
            <span class="muted small">{data.words.length} từ trong kho</span>
          </div>
          <ul class="words">
            {#each data.words.slice(0, wordsShown) as w (w.id)}
              {@const m = wordMeaning(w)}
              <li class="word">
                <div class="w-top">
                  <span class="ja w">{#each [...w.written] as c, i (i)}<span class:hit={c === data.literal}>{c}</span>{/each}</span>
                  {#if w.jlpt_level}<span class="badge ok">N{w.jlpt_level}</span>{/if}
                </div>
                {#if w.written !== w.reading}<div class="ja rd2">{w.reading}</div>{/if}
                <div class="wm" class:en={m.english}>{m.text}</div>
                {#if m.english}<div class="en-tag">tiếng Anh · đang chờ dịch</div>{/if}
              </li>
            {/each}
          </ul>
          {#if data.words.length > wordsShown}
            <div class="more-words">
              <button class="btn soft sm" type="button" onclick={() => (wordsShown += 8)}>
                Hiện thêm {Math.min(8, data.words.length - wordsShown)} từ
              </button>
            </div>
          {/if}
        </section>
      {/if}
    </div>

    <div class="stack-lg">
      <section class="card vi" class:reveal={!fromCache} style="--i: 2" aria-labelledby="k-vi" data-ai-fresh>
        <h2 id="k-vi">Nghĩa và cách nhớ</h2>
        <EditableField
          itemId={data.id}
          field="meanings_vi"
          label="Nghĩa tiếng Việt"
          list
          value={data.meanings_vi?.value ?? []}
          origin={data.meanings_vi?.origin ?? ''}
          placeholder="Chưa có"
        />
        <EditableField
          itemId={data.id}
          field="mnemonic"
          label={data.mnemonic?.origin === 'manual'
            ? 'Mẹo nhớ'
            : `Mẹo nhớ do ${brand.features.coach} nghĩ ra, không phải nguồn gốc thật của chữ`}
          multiline
          value={data.mnemonic?.value ?? ''}
          origin={data.mnemonic?.origin ?? ''}
          placeholder="Chưa có"
        />
        <div class="coach">
          {#if data.job}
            <span
              class="badge"
              class:ok={data.job.status === 'done'}
              class:bad={data.job.status === 'failed'}
              class:warn={data.job.status !== 'done' && data.job.status !== 'failed'}
            >
              {brand.features.coach}:
              {data.job.status === 'done' ? 'đã soạn' : data.job.status === 'failed' ? 'soạn chưa được' : 'đang chờ soạn'}
            </span>
          {/if}
          <button class="btn link" disabled={busy} onclick={regenerate}>
            {data.job ? 'Soạn lại' : `Nhờ ${brand.features.coach} soạn`}
          </button>
        </div>
        {#if !data.ai_enabled}
          <p class="muted small off">{brand.features.coach} chưa kết nối: việc soạn sẽ chờ tới khi kết nối.</p>
        {/if}
      </section>
    </div>
  </div>

  {#if data.shared.some((g) => g.kanji.length)}
    <div class="section-head"><h2>Chữ chung thành phần</h2></div>
    <p class="muted small shared-lead">Cùng một mảnh thì thường gợi nhớ cho nhau: xem lướt để thấy mối liên hệ.</p>
    <div class="grid-auto shared">
      {#each data.shared as g (g.component)}
        {#if g.kanji.length}
          <div class="card flat group">
            <div class="group-head">
              <span>Có <span class="ja comp">{g.component}</span></span>
              <a href={href('component', g.component)}>Xem {g.total_others + 1} chữ</a>
            </div>
            <div class="chips">
              {#each g.kanji as k (k.ch)}
                <a class="chip ja" href={href('kanji', k.ch)} title={k.han_viet.join(', ') || k.meaning || ''}>{k.ch}</a>
              {/each}
            </div>
          </div>
        {/if}
      {/each}
    </div>
  {/if}
{/if}

<style>
  .back {
    display: inline-flex;
    align-items: center;
    gap: 2px;
    min-height: 44px;
    margin: -8px 0 4px -6px;
    padding: 0 10px 0 4px;
    border: 0;
    border-radius: 10px;
    background: none;
    color: var(--muted);
    font: inherit;
    font-weight: 600;
    cursor: pointer;
    transition: color var(--dur-fast);
  }
  @media (hover: hover) {
    .back:hover {
      color: var(--theme);
    }
  }

  /* Đầu chữ: chữ rất lớn bên trái, âm Hán Việt, nghĩa và cách đọc bên phải. */
  .hero {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 14px 20px;
    align-items: center;
    padding: 18px;
    background:
      radial-gradient(120% 140% at 0% 0%, color-mix(in srgb, var(--accent) 16%, transparent), transparent 60%),
      linear-gradient(180deg, var(--theme-soft), var(--card) 85%);
  }
  .hero-top {
    grid-column: 1 / -1;
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 12px;
  }
  .hero-top .eyebrow {
    margin: 0;
  }
  .strokes {
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--muted);
  }
  /* Ô chữ: có đường kẻ chữ thập mờ như ô tập viết */
  .glyph::before,
  .glyph::after {
    content: '';
    position: absolute;
    pointer-events: none;
    border: 0 dashed color-mix(in srgb, var(--theme) 22%, transparent);
  }
  .glyph::before {
    top: 10px;
    bottom: 10px;
    left: 50%;
    border-left-width: 1px;
  }
  .glyph::after {
    left: 10px;
    right: 10px;
    top: 50%;
    border-top-width: 1px;
  }
  .glyph {
    position: relative;
    display: grid;
    place-items: center;
    width: 96px;
    height: 96px;
    border-radius: var(--radius);
    background: var(--card);
    border: 1px solid var(--line);
    box-shadow: var(--shadow);
    font-size: 4rem;
    line-height: 1;
  }
  @media (min-width: 560px) {
    .glyph {
      width: 150px;
      height: 150px;
      font-size: 6.6rem;
    }
  }
  @media (min-width: 1024px) {
    .hero {
      gap: 14px 36px;
      padding: 28px 32px;
    }
    .glyph {
      width: 200px;
      height: 200px;
      border-radius: var(--radius-lg);
      font-size: 9rem;
    }
  }
  .info {
    min-width: 0;
    display: grid;
    gap: 6px;
  }
  .info .eyebrow {
    margin: 0;
  }
  .hv-label {
    margin-bottom: -4px;
  }
  .hanviet {
    font-size: var(--fs-2xl);
    font-weight: 780;
    color: var(--theme-ink);
    text-transform: uppercase;
    letter-spacing: 0.02em;
    line-height: 1.15;
  }
  @media (min-width: 1024px) {
    .hanviet {
      font-size: 2.6rem;
    }
  }
  .hanviet :global(.value.blank) {
    font-size: var(--fs-md);
    font-weight: 500;
    text-transform: none;
    letter-spacing: 0;
  }
  .mean-main {
    margin: 0;
    font-size: var(--fs-lg);
    font-weight: 600;
  }
  .mean-note {
    margin: 0;
    font-size: var(--fs-xs);
    color: var(--muted);
    max-width: 56ch;
  }
  .readings {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    margin-top: 6px;
  }
  .rd {
    display: grid;
    gap: 0;
    min-width: 0;
    padding: 8px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: color-mix(in srgb, var(--card) 85%, transparent);
  }
  .rd .eyebrow {
    margin: 0;
  }
  .rd-val {
    font-size: var(--fs-lg);
    font-weight: 650;
    line-height: 1.35;
  }
  .hero-actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
    margin-top: 8px;
  }
  @media (max-width: 559.98px) {
    /* Điện thoại: phần thông tin chiếm cả hàng dưới chữ cho đủ chỗ. */
    .info {
      display: contents;
    }
    .info > * {
      grid-column: 1 / -1;
    }
    .info > .hv-label {
      grid-column: 2;
      grid-row: 2;
      align-self: end;
      margin: 0;
    }
    .info > .hanviet {
      grid-column: 2;
      grid-row: 3;
      align-self: start;
    }
    .glyph {
      grid-column: 1;
      grid-row: 2 / span 2;
    }
    .hero-actions .btn {
      width: 100%;
    }
  }
  .msg {
    margin: 12px 0 0;
    padding: 10px 14px;
    border-radius: var(--radius-sm);
    background: var(--theme-soft);
    color: var(--theme-ink);
  }

  .sk-hero {
    height: 230px;
    border-radius: var(--radius);
  }
  .sk-block {
    height: 180px;
  }

  .body {
    margin-top: 20px;
  }
  .body h2 {
    margin: 0 0 8px;
  }
  .lead {
    margin: 0 0 16px;
    color: var(--muted);
    font-size: var(--fs-sm);
    max-width: 62ch;
  }

  /* Công thức cấu tạo: chữ = mảnh + mảnh + mảnh */
  .formula {
    display: flex;
    flex-wrap: wrap;
    align-items: stretch;
    gap: 8px;
  }
  .op {
    align-self: center;
    font-size: var(--fs-xl);
    font-weight: 700;
    color: var(--faint);
  }
  .res {
    display: none;
  }
  @media (min-width: 560px) {
    .res {
      display: grid;
      place-items: center;
      width: 86px;
      border-radius: var(--radius);
      background: var(--theme-soft);
      color: var(--theme-ink);
      font-size: 3rem;
      font-weight: 650;
    }
    .res + .op {
      display: block;
    }
  }
  @media (max-width: 559.98px) {
    .res + .op {
      display: none;
    }
  }
  .part {
    display: grid;
    justify-items: center;
    align-content: start;
    gap: 1px;
    flex: 1 1 84px;
    max-width: 140px;
    padding: 12px 8px 10px;
    border: 1px solid transparent;
    border-radius: var(--radius);
    background: var(--tint, var(--surface-2));
    color: inherit;
    text-align: center;
    text-decoration: none;
    transition:
      border-color var(--dur-fast),
      transform var(--dur-fast) var(--ease);
  }
  .part:nth-of-type(3n + 1) {
    --tint: color-mix(in srgb, var(--theme) 10%, #fff);
  }
  .part:nth-of-type(3n + 2) {
    --tint: #eceefb;
  }
  .part:nth-of-type(3n) {
    --tint: #f8f0e1;
  }
  .part:active {
    transform: scale(0.97);
  }
  @media (hover: hover) {
    .part:hover {
      border-color: var(--theme);
    }
  }
  .pm.unknown {
    color: var(--faint);
    font-style: italic;
  }
  .pg {
    font-size: 2.6rem;
    line-height: 1.15;
  }
  .phv {
    font-size: var(--fs-xs);
    font-weight: 750;
    letter-spacing: 0.03em;
    text-transform: uppercase;
    color: var(--theme-ink);
  }
  .pm {
    max-width: 100%;
    font-size: var(--fs-sm);
    line-height: 1.3;
    color: var(--text);
    overflow-wrap: anywhere;
  }
  .pc {
    margin-top: 2px;
    font-size: var(--fs-xs);
    color: var(--faint);
  }
  .src {
    margin: 12px 0 0;
    font-size: var(--fs-xs);
    color: var(--faint);
  }
  .map {
    margin-top: 14px;
    height: auto;
    padding-top: 8px;
    padding-bottom: 8px;
    text-align: center;
  }

  .section-head.tight {
    margin: 0 0 12px;
  }
  .section-head.tight h2 {
    margin: 0;
  }

  /* Từ ví dụ: ô vuông vức, chữ kanji đang học tô màu chủ đạo */
  .words {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }
  .word {
    display: grid;
    align-content: start;
    gap: 2px;
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }
  .w-top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 2px 8px;
  }
  .w {
    font-size: 1.6rem;
    font-weight: 650;
    line-height: 1.25;
  }
  .w .hit {
    color: var(--theme);
  }
  .rd2 {
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .wm {
    font-size: var(--fs-sm);
    line-height: 1.35;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
  }
  .wm.en {
    color: var(--muted);
    font-style: italic;
  }

  .en-tag {
    margin-top: 2px;
    font-size: var(--fs-xs, 0.75rem);
    color: var(--muted);
  }

  .rd-note {
    font-size: var(--fs-xs, 0.75rem);
    color: var(--muted);
  }

  .more-words {
    display: flex;
    justify-content: center;
    margin-top: 12px;
  }
  .vi {
    display: grid;
    gap: 16px;
  }
  .vi h2 {
    margin-bottom: 0;
  }
  .coach {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 4px 8px;
    padding-top: 4px;
    border-top: 1px solid var(--line);
  }
  .coach .badge {
    white-space: normal;
  }
  .off {
    margin: -8px 0 0;
  }

  .shared-lead {
    margin: -4px 0 12px;
  }
  .group-head {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    gap: 12px;
    margin-bottom: 10px;
  }
  .group-head a {
    font-size: var(--fs-sm);
    font-weight: 600;
    text-decoration: none;
  }
  .comp {
    font-size: 1.3rem;
    font-weight: 650;
  }
  .group .chip {
    background: var(--card);
  }
  .shared {
    grid-template-columns: repeat(auto-fill, minmax(min(100%, 300px), 1fr));
    align-items: start;
  }
</style>

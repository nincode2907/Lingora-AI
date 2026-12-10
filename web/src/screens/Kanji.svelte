<script>
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api, peek } from '../api.js';
  import { href } from '../router.js';
  import EditableField from '../components/EditableField.svelte';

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
  <!-- Khung chờ: đầu chữ + ô thông tin. -->
  <div aria-hidden="true">
    <div class="skeleton sk-hero"></div>
    <div class="facts" style="margin-top: 16px">
      {#each [0, 1, 2, 3] as n (n)}
        <div class="skeleton sk-fact"></div>
      {/each}
    </div>
    <div class="skeleton sk-block" style="margin-top: 16px"></div>
  </div>
{:else}
  <header class="hero card raised" class:reveal={!fromCache}>
    <div class="glyph ja" aria-label={`Chữ ${data.literal}`}>{data.literal}</div>
    <div class="info">
      <p class="eyebrow">Kanji · {joyoLabel(data)}</p>
      <div class="hanviet">
        <EditableField
          itemId={data.id}
          field="han_viet"
          list
          value={data.han_viet}
          origin={data.han_viet_origin ?? ''}
          aiLabel="AI điền"
          sourceLabel="Unihan"
          placeholder={data.han_viet_origin ? 'Không có âm Hán Việt' : 'Âm Hán Việt: chưa có dữ liệu'}
        />
      </div>
      {#if data.meanings.length}
        <p class="en">Tiếng Anh (KANJIDIC2): {data.meanings.join('; ')}</p>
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
  </header>

  {#if notice}<p class="msg" role="status">{notice}</p>{/if}
  {#if error}<p class="error">{error}</p>{/if}

  <div class="facts" class:reveal={!fromCache} style="--i: 1">
    <div class="fact">
      <span class="eyebrow">Âm On</span>
      <span class="ja val">{data.on.length ? data.on.join('、') : '—'}</span>
    </div>
    <div class="fact">
      <span class="eyebrow">Âm Kun</span>
      <span class="ja val">{data.kun.length ? data.kun.join('、') : '—'}</span>
    </div>
    <div class="fact">
      <span class="eyebrow">Số nét</span>
      <span class="val">{data.strokes ?? '—'}</span>
    </div>
    <div class="fact">
      <span class="eyebrow">Nhóm chữ</span>
      <span class="val">{joyoLabel(data)}</span>
    </div>
  </div>

  <div class="section-head"><h2>Cấu tạo</h2></div>
  <section class="card" class:reveal={!fromCache} style="--i: 2">
    {#if data.components.length}
      <div class="chips parts">
        {#each data.components as c (c.ch)}
          <a class="chip ja part" href={href('component', c.ch)} title={`${c.kanji_count} chữ có thành phần này`}>{c.ch}</a>
        {/each}
      </div>
    {:else}
      <p class="muted small">Chưa có dữ liệu cấu tạo.</p>
    {/if}
    {#if data.as_component_count > 0}
      <a class="btn soft sm map" href={href('component', data.literal)}>
        Bản đồ {data.as_component_count} chữ có thành phần <span class="ja">{data.literal}</span>
      </a>
    {/if}
  </section>

  <div class="section-head"><h2>Nghĩa và cách nhớ</h2></div>
  <section class="card vi" class:reveal={!fromCache} style="--i: 3">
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
          {data.job.status === 'done'
            ? 'đã soạn'
            : data.job.status === 'failed'
              ? `soạn lỗi (${data.job.error ?? ''})`
              : 'đang chờ soạn'}
        </span>
      {/if}
      <button class="btn link" disabled={busy} onclick={regenerate}>
        {data.job ? 'Soạn lại' : `Nhờ ${brand.features.coach} soạn`}
      </button>
    </div>
  </section>

  {#if data.shared.some((g) => g.kanji.length)}
    <div class="section-head"><h2>Chữ chung thành phần</h2></div>
    <div class="stack">
      {#each data.shared as g (g.component)}
        {#if g.kanji.length}
          <div class="card flat group">
            <div class="group-head">
              <span>Có <span class="ja comp">{g.component}</span></span>
              <a href={href('component', g.component)}>Xem bản đồ ({g.total_others + 1} chữ)</a>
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

  {#if data.words.length}
    <div class="section-head"><h2>Từ có chữ này trong kho</h2><span class="muted small">{data.words.length} từ</span></div>
    <ul class="grid-auto words">
      {#each data.words as w (w.id)}
        <li class="card word">
          <div class="w-top">
            <span class="ja w">{w.written}</span>
            {#if w.written !== w.reading}<span class="ja muted">【{w.reading}】</span>{/if}
            {#if w.jlpt_level}<span class="badge ok">N{w.jlpt_level}</span>{/if}
          </div>
          {#if w.meanings.length}<div class="small muted">{w.meanings[0]}</div>{/if}
        </li>
      {/each}
    </ul>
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

  /* Đầu chữ */
  .hero {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr);
    gap: 4px 18px;
    align-items: center;
    padding: 18px;
    background: linear-gradient(180deg, var(--theme-soft), var(--card) 75%);
  }
  .glyph {
    display: grid;
    place-items: center;
    width: 104px;
    height: 104px;
    border-radius: var(--radius);
    background: var(--card);
    border: 1px solid var(--line);
    box-shadow: var(--shadow-sm);
    font-size: 4.6rem;
    line-height: 1;
  }
  .info {
    min-width: 0;
    display: grid;
    gap: 2px;
  }
  .info .eyebrow {
    margin: 0;
  }
  .hanviet {
    font-size: var(--fs-xl);
    font-weight: 750;
    color: var(--theme-ink);
    text-transform: uppercase;
    letter-spacing: 0.01em;
  }
  .hanviet :global(.value.blank) {
    font-size: var(--fs-md);
    font-weight: 500;
    text-transform: none;
    letter-spacing: 0;
  }
  .en {
    margin: 0;
    font-size: var(--fs-sm);
    color: var(--muted);
  }
  .hero-actions {
    grid-column: 1 / -1;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px 12px;
    margin-top: 12px;
  }
  @media (max-width: 479.98px) {
    .glyph {
      width: 88px;
      height: 88px;
      font-size: 3.8rem;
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
    height: 190px;
    border-radius: var(--radius);
  }
  .sk-fact {
    height: 64px;
    border-radius: var(--radius-sm);
  }
  .sk-block {
    height: 140px;
  }

  /* Thông tin chữ: bốn ô nhỏ thay cho bảng */
  .facts {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
    margin-top: 16px;
  }
  @media (min-width: 560px) {
    .facts {
      grid-template-columns: repeat(4, minmax(0, 1fr));
    }
  }
  .fact {
    display: grid;
    gap: 2px;
    padding: 12px 14px;
    border: 1px solid var(--line);
    border-radius: var(--radius-sm);
    background: var(--card);
  }
  .fact .eyebrow {
    margin: 0;
  }
  .fact .val {
    font-size: var(--fs-md);
    font-weight: 650;
    line-height: 1.35;
  }

  .parts {
    gap: 10px;
  }
  .part {
    min-width: 60px;
    min-height: 60px;
    border-radius: 14px;
    font-size: 1.8rem;
    background: var(--surface-2);
  }
  .map {
    margin-top: 14px;
  }
  .vi {
    display: grid;
    gap: 16px;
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

  .words {
    list-style: none;
    margin: 0;
    padding: 0;
  }
  .word {
    display: grid;
    gap: 2px;
    padding: 12px 14px;
  }
  .w-top {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 8px;
  }
  .w {
    font-size: 1.35rem;
    font-weight: 650;
  }
</style>

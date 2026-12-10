<script>
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import { href } from '../router.js';
  import EditableField from '../components/EditableField.svelte';

  let { ch } = $props();

  let data = $state(null);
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

  const joyoLabel = (k) => {
    if (!k.grade) return 'Không thuộc jōyō';
    if (k.grade <= 6) return `Jōyō, lớp ${k.grade}`;
    if (k.grade === 8) return 'Jōyō (trung học)';
    return 'Jinmeiyō (tên người)';
  };
</script>

<p class="back"><button class="btn link" onclick={() => history.back()}>← Quay lại</button></p>

{#if notice}
  <p class="muted small">{notice}</p>
{/if}

{#if error && !data}
  <p class="error">{error}</p>
{:else if !data}
  <p class="muted">Đang tải…</p>
{:else}
  <section class="card head">
    <div class="literal ja">{data.literal}</div>
    <div class="info">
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
        <div class="muted small">Tiếng Anh (KANJIDIC2): {data.meanings.join('; ')}</div>
      {/if}
    </div>
  </section>

  {#if error}<p class="error">{error}</p>{/if}

  <section class="card practice">
    {#if data.card}
      <p class="small">Chữ này đang ở lịch ôn: {formatDue(data.card.due)} · đã ôn {data.card.reps} lần.</p>
    {:else}
      <button class="btn primary block" disabled={busy} onclick={practice}>Luyện tập chữ này</button>
    {/if}
  </section>

  <section class="card vi">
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
    {#if data.job}
      <p class="muted small">
        {brand.features.coach}:
        {data.job.status === 'done'
          ? 'đã soạn'
          : data.job.status === 'failed'
            ? `soạn lỗi (${data.job.error ?? ''})`
            : 'đang chờ soạn'}
      </p>
    {/if}
    <button class="btn link" disabled={busy} onclick={regenerate}>
      {data.job ? 'Soạn lại' : `Nhờ ${brand.features.coach} soạn`}
    </button>
  </section>

  <section class="card">
    <div class="table-wrap">
      <table>
        <tbody>
          <tr>
            <th>Âm On</th>
            <td class="ja">{data.on.length ? data.on.join('、') : '—'}</td>
          </tr>
          <tr>
            <th>Âm Kun</th>
            <td class="ja">{data.kun.length ? data.kun.join('、') : '—'}</td>
          </tr>
          <tr>
            <th>Số nét</th>
            <td>{data.strokes ?? '—'}</td>
          </tr>
          <tr>
            <th>Nhóm chữ</th>
            <td>{joyoLabel(data)}</td>
          </tr>
          <tr>
            <th>Cấu tạo</th>
            <td class="ja">
              {#if data.components.length}
                {#each data.components as c, i (c.ch)}
                  {#if i > 0}<span class="plus"> + </span>{/if}<a class="part" href={href('component', c.ch)}>{c.ch}</a>
                {/each}
              {:else}
                <span class="muted">chưa có dữ liệu</span>
              {/if}
            </td>
          </tr>
        </tbody>
      </table>
    </div>
    {#if data.as_component_count > 0}
      <p class="small">
        <a href={href('component', data.literal)}>Bản đồ {data.as_component_count} chữ có thành phần {data.literal}</a>
      </p>
    {/if}
  </section>

  {#if data.shared.some((g) => g.kanji.length)}
    <h2>Chữ chung thành phần</h2>
    {#each data.shared as g (g.component)}
      {#if g.kanji.length}
        <div class="group">
          <div class="group-head">
            <span>Có <span class="ja">{g.component}</span></span>
            <a class="small" href={href('component', g.component)}>Xem bản đồ ({g.total_others + 1} chữ)</a>
          </div>
          <div class="chips">
            {#each g.kanji as k (k.ch)}
              <a class="chip ja" href={href('kanji', k.ch)} title={k.han_viet.join(', ') || k.meaning || ''}>{k.ch}</a>
            {/each}
          </div>
        </div>
      {/if}
    {/each}
  {/if}

  {#if data.words.length}
    <h2>Từ có chữ này trong kho</h2>
    <ul class="words">
      {#each data.words as w (w.id)}
        <li>
          <span class="ja w">{w.written}</span>
          {#if w.written !== w.reading}<span class="ja muted">【{w.reading}】</span>{/if}
          {#if w.jlpt_level}<span class="badge">N{w.jlpt_level}</span>{/if}
          {#if w.meanings.length}<div class="small muted">{w.meanings[0]}</div>{/if}
        </li>
      {/each}
    </ul>
  {/if}
{/if}

<style>
  .back {
    margin: 0 0 8px;
  }
  .head {
    display: flex;
    gap: 16px;
    align-items: center;
  }
  .literal {
    font-size: 4.5rem;
    line-height: 1;
    min-width: 88px;
    text-align: center;
  }
  .info {
    display: grid;
    gap: 4px;
    flex: 1;
  }
  .hanviet {
    font-size: 1.3rem;
    font-weight: 700;
    color: var(--theme);
    text-transform: uppercase;
  }
  section.card + section.card,
  .error + section.card {
    margin-top: 12px;
  }
  .practice p {
    margin: 0;
  }
  .vi {
    display: grid;
    gap: 10px;
  }
  th {
    width: 34%;
  }
  .part {
    font-size: 1.3rem;
    text-decoration: none;
  }
  .plus {
    color: var(--muted);
  }
  .group {
    margin-bottom: 14px;
  }
  .group-head {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
    margin-bottom: 6px;
  }
  .words {
    list-style: none;
    padding: 0;
    margin: 0;
    display: grid;
    gap: 8px;
  }
  .words li {
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 10px;
    padding: 8px 12px;
  }
  .w {
    font-size: 1.2rem;
  }
</style>

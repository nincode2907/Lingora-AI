<script>
  import { onMount } from 'svelte';
  import { api } from '../api.js';
  import { href } from '../router.js';

  let { ch } = $props();

  let data = $state(null);
  let error = $state('');

  onMount(async () => {
    try {
      data = await api.kanji(ch);
    } catch (e) {
      error = e.message;
    }
  });

  const joyoLabel = (k) => {
    if (!k.grade) return 'Không thuộc jōyō';
    if (k.grade <= 6) return `Jōyō, lớp ${k.grade}`;
    if (k.grade === 8) return 'Jōyō (trung học)';
    return 'Jinmeiyō (tên người)';
  };
</script>

<p class="back"><button class="btn link" onclick={() => history.back()}>← Quay lại</button></p>

{#if error}
  <p class="error">{error}</p>
{:else if !data}
  <p class="muted">Đang tải…</p>
{:else}
  <section class="card head">
    <div class="literal ja">{data.literal}</div>
    <div class="info">
      <div class="hanviet">
        {#if data.han_viet.length}
          {data.han_viet.join(', ')}
        {:else}
          <span class="muted small">Âm Hán Việt: chưa có dữ liệu</span>
        {/if}
      </div>
      {#if data.meanings.length}
        <div>{data.meanings.join('; ')}</div>
        <div class="muted small">Nghĩa tiếng Anh, tạm</div>
      {/if}
    </div>
  </section>

  <section class="card">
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
  }
  .hanviet {
    font-size: 1.3rem;
    font-weight: 700;
    color: var(--theme);
    text-transform: uppercase;
  }
  section.card + section.card {
    margin-top: 12px;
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

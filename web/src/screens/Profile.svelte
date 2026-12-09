<script>
  /** Hồ sơ kỹ năng. Mốc 4 có «Đọc hiểu»: số lượt đã làm, tỉ lệ đúng 7 và 30 ngày, lần làm gần nhất. */
  import { onMount } from 'svelte';
  import { api } from '../api.js';

  let skills = $state(null);
  let error = $state('');

  onMount(async () => {
    try {
      skills = await api.profileSkills();
    } catch (e) {
      error = e.message;
    }
  });

  function when(ts) {
    if (!ts) return 'chưa làm';
    return new Date(ts).toLocaleString('vi-VN', { dateStyle: 'medium', timeStyle: 'short' });
  }
</script>

<h1>Hồ sơ</h1>

{#if error}<p class="error">{error}</p>{/if}

{#if skills}
  <section class="card">
    <h2>Đọc hiểu</h2>
    <p class="small muted">Lần làm gần nhất: {when(skills.reading.last_at)} · tổng {skills.reading.attempts} lượt</p>
    <table>
      <thead>
        <tr><th>Khoảng</th><th class="num">Lượt</th><th class="num">Câu đúng</th><th class="num">Tỉ lệ</th></tr>
      </thead>
      <tbody>
        {#each skills.reading.recent as r (r.days)}
          <tr>
            <td>{r.days} ngày</td>
            <td class="num">{r.attempts}</td>
            <td class="num">{r.correct}/{r.total}</td>
            <td class="num">{r.percent === null ? '—' : `${r.percent}%`}</td>
          </tr>
        {/each}
      </tbody>
    </table>
    <p><a class="btn block" href="#/reading">Làm bài đọc</a></p>
  </section>
{:else if !error}
  <p class="muted">Đang tải…</p>
{/if}

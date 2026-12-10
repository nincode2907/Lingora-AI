<script>
  /** Hồ sơ kỹ năng. Mốc 4 có «Đọc hiểu»: số lượt đã làm, tỉ lệ đúng 7 và 30 ngày, lần làm gần nhất. */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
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

<section class="card">
  <h2>Mục tiêu và lộ trình</h2>
  <p class="muted small">Đổi mục tiêu hoặc thời gian học thì lộ trình tính lại, kèm lý do; thành tựu giữ nguyên.</p>
  <a class="btn block" href="#/onboarding">Đổi mục tiêu</a>
  <a class="btn block" href="#/roadmap">Xem lộ trình</a>
</section>

<section class="card">
  <h2>{brand.features.coach}</h2>
  <p class="muted small">Hàng đợi việc AI chạy ở nền, kết nối codex-server, chọn model và mức effort.</p>
  <a class="btn block" href="#/ai">Mở {brand.features.coach}</a>
</section>

{#if error}<p class="error">{error}</p>{/if}

{#if skills}
  <section class="card">
    <h2>Đọc hiểu</h2>
    <p class="small muted">Lần làm gần nhất: {when(skills.reading.last_at)} · tổng {skills.reading.attempts} lượt</p>
    <div class="table-wrap">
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
    </div>
    <p><a class="btn block" href="#/reading">Làm bài đọc</a></p>
  </section>
{:else if !error}
  <p class="muted">Đang tải…</p>
{/if}

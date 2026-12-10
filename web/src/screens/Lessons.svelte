<script>
  /**
   * Bài học: sếp chọn một cấp JLPT hoặc một chủ đề, app lấy từ trong dữ liệu JLPT rồi Lingora Coach
   * soạn nghĩa tiếng Việt và câu ví dụ ở nền. Chủ đề do Lingora Coach gắn cho từng từ.
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';

  let lessons = $state([]);
  let topics = $state([]);
  let jobs = $state(null);
  let aiEnabled = $state(false);
  let wordsPerLesson = $state(10);
  let busy = $state(false);
  let error = $state('');
  let notice = $state('');
  let tagLevel = $state(5);

  // Còn việc AI đang chờ hoặc đang chạy (và đã nối codex-server) thì tải lại định kỳ để số việc và
  // số từ theo chủ đề cập nhật; hết việc thì dừng.
  const POLL_MS = 5000;
  let timer = null;
  let closed = false;

  function pollWhileWaiting() {
    clearTimeout(timer);
    const waiting = aiEnabled && jobs && jobs.counts.pending + jobs.counts.running > 0;
    if (waiting && !closed) timer = setTimeout(load, POLL_MS);
  }

  async function load() {
    try {
      const [l, t, j] = await Promise.all([api.lessons(), api.topics(), api.aiJobs()]);
      lessons = l.lessons;
      aiEnabled = l.ai_enabled;
      wordsPerLesson = l.words_per_lesson;
      topics = t.topics;
      jobs = j;
    } catch (e) {
      error = e.message;
    }
    pollWhileWaiting();
  }

  async function create(body) {
    busy = true;
    error = '';
    try {
      const page = await api.createLesson(body);
      location.hash = `#/lesson/${page.id}`;
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  async function tag() {
    busy = true;
    error = '';
    notice = '';
    try {
      const out = await api.tagTopics(Number(tagLevel));
      notice = out.queued
        ? `Đã xếp ${out.queued} việc gắn chủ đề cho từ N${out.level}; ${brand.features.coach} làm ở nền.`
        : `Mọi từ N${out.level} đã có chủ đề (hoặc đang chờ gắn).`;
      await load();
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    load();
    return () => {
      closed = true;
      clearTimeout(timer);
    };
  });
</script>

<h1>Bài học</h1>

{#if error}<p class="error">{error}</p>{/if}
{#if notice}<p class="muted small">{notice}</p>{/if}

{#if jobs}
  <p class="ai small" class:off={!aiEnabled}>
    {#if aiEnabled}
      {brand.features.coach}: {jobs.counts.pending + jobs.counts.running} việc đang chờ hoặc đang chạy{#if jobs.counts.failed}, {jobs.counts.failed} việc lỗi{/if}.
    {:else}
      Chưa nối codex-server: bài vẫn tạo được từ dữ liệu JLPT và học được ngay; nghĩa tiếng Việt và câu ví dụ sẽ được soạn khi nối.
    {/if}
  </p>
{/if}

<!-- Laptop: tạo bài bên trái, danh sách bài đã tạo bên phải. -->
<div class="split">
  <div>
    <h2>Theo cấp độ</h2>
    <p class="muted small">Mỗi bài {wordsPerLesson} từ chưa học, từ thông dụng trước.</p>
    <div class="levels">
      {#each [5, 4, 3, 2, 1] as level (level)}
        <button class="btn" disabled={busy} onclick={() => create({ level })}>N{level}</button>
      {/each}
    </div>

    <h2>Ngữ pháp</h2>
    <p class="muted small">
      Mỗi bài vài mẫu ngữ pháp chưa học của cấp đã chọn, theo thứ tự học của danh sách.
      <a href="#/grammar">Xem tất cả mẫu</a>
    </p>
    <div class="levels">
      {#each [5, 4, 3, 2, 1] as level (level)}
        <button class="btn" disabled={busy} onclick={() => create({ grammar_level: level })}>N{level}</button>
      {/each}
    </div>

    <h2>Theo chủ đề</h2>
    {#if topics.some((t) => t.words > 0)}
      <div class="topics">
        {#each topics.filter((t) => t.words > 0) as t (t.slug)}
          <button class="btn topic" disabled={busy} onclick={() => create({ topic: t.slug })}>
            <span>{t.name}</span><span class="muted small">{t.words} từ</span>
          </button>
        {/each}
      </div>
    {:else}
      <p class="muted small">Chưa có từ nào được gắn chủ đề.</p>
    {/if}
    <div class="tag">
      <select bind:value={tagLevel} aria-label="Cấp cần gắn chủ đề">
        {#each [5, 4, 3, 2, 1] as level (level)}
          <option value={level}>N{level}</option>
        {/each}
      </select>
      <button class="btn" disabled={busy} onclick={tag}>Nhờ {brand.features.coach} gắn chủ đề</button>
    </div>
  </div>

  <div>
    <h2>Bài đã tạo</h2>
    {#if lessons.length}
      <ul class="list">
        {#each lessons as l (l.id)}
          <li>
            <a href={`#/lesson/${l.id}`}>
              <strong>{l.title}</strong>
              <span class="muted small">{l.word_count} {l.item_kind === 'grammar' ? 'mẫu' : 'từ'} · {l.scheduled_at ? 'đã thêm vào lịch ôn' : 'chưa thêm vào lịch ôn'}</span>
            </a>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="muted">Chưa có bài nào.</p>
    {/if}
  </div>
</div>

<style>
  .ai {
    background: #e7f6f1;
    border-radius: 10px;
    padding: 8px 10px;
  }
  .ai.off {
    background: #fff4dc;
  }
  .levels {
    display: grid;
    grid-template-columns: repeat(5, 1fr);
    gap: 8px;
  }
  .topics {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 8px;
  }
  .topic {
    flex-direction: column;
    align-items: flex-start;
    height: auto;
    padding: 8px 12px;
    text-align: left;
    font-weight: 500;
  }
  .tag {
    display: flex;
    gap: 8px;
    margin-top: 10px;
  }
  select {
    min-height: 48px;
    border-radius: 12px;
    border: 1px solid var(--line);
    padding: 0 10px;
    font: inherit;
    background: var(--card);
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .list a {
    display: grid;
    gap: 2px;
    padding: 10px 12px;
    background: var(--card);
    border: 1px solid var(--line);
    border-radius: 12px;
    text-decoration: none;
    color: var(--text);
    transition:
      border-color var(--dur-fast),
      transform var(--dur-fast) var(--ease);
  }
  .list a:active {
    transform: scale(0.99);
  }
  @media (hover: hover) {
    .list a:hover {
      border-color: var(--theme);
    }
  }
  .tag select {
    min-width: 0;
  }
  .tag .btn {
    flex: 1;
  }
  .levels .btn {
    padding: 0 4px;
  }
</style>

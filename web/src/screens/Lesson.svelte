<script>
  /**
   * Xem một bài: nghĩa tiếng Việt, âm Hán Việt, cảnh báo, câu ví dụ và kanji của các từ; sửa tay ngay
   * tại chỗ (bản sửa tay luôn thắng khi soạn lại); «Thêm vào lịch ôn»; «Soạn lại».
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import { href } from '../router.js';
  import EditableField from '../components/EditableField.svelte';
  import OriginBadge from '../components/OriginBadge.svelte';
  import SourceDocs from '../components/SourceDocs.svelte';

  let { id } = $props();

  let data = $state(null);
  let error = $state('');
  let notice = $state('');
  let busy = $state(false);

  const JOB_LABEL = {
    pending: 'đang chờ soạn',
    running: 'đang soạn',
    done: 'đã soạn',
    failed: 'soạn lỗi',
  };

  // Còn việc AI đang chờ hoặc đang chạy (và đã nối codex-server) thì tải lại định kỳ để hiện kết quả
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
  // Việc AI đã xong mà vẫn chưa có thì báo «thiếu âm Hán Việt» để sếp bổ sung.

  onMount(() => {
    load();
    return () => {
      closed = true;
      clearTimeout(timer);
    };
  });
</script>

<p class="back"><a class="btn link" href="#/lessons">← Bài học</a></p>

{#if error}<p class="error">{error}</p>{/if}
{#if notice}<p class="muted small">{notice}</p>{/if}

{#if !data && !error}
  <p class="muted">Đang tải…</p>
{:else if data}
  <h1>{data.title}</h1>
  {#if !data.ai_enabled}
    <p class="ai off small">
      Chưa nối codex-server: nội dung {brand.features.coach} soạn sẽ hiện khi nối. Bài vẫn thêm vào lịch ôn được.
    </p>
  {/if}
  <div class="toolbar">
    <button class="btn primary" disabled={busy} onclick={schedule}>
      {data.scheduled_at ? 'Thêm lại vào lịch ôn' : 'Thêm vào lịch ôn'}
    </button>
    <button class="btn" disabled={busy} onclick={regenerate}>Soạn lại cả bài</button>
  </div>

  {#each data.grammar ?? [] as g (g.id)}
    {@const j = job(g.id)}
    <section class="card word">
      <div class="word-head">
        <div>
          <a class="ja written" href={href('grammar', String(g.id))}>{g.pattern}</a>
          {#if g.level}<span class="badge">N{g.level}</span>{/if}
        </div>
        {#if j}
          <span class="job {j.status}">{JOB_LABEL[j.status] ?? j.status}</span>
        {/if}
      </div>
      {#if j?.status === 'failed'}
        <p class="error small">
          {j.error}
          <button class="btn link" disabled={busy} onclick={() => retry(j.id)}>Thử lại</button>
        </p>
      {/if}
      <p>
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
      <p class="small">
        <a href={href('grammar', String(g.id))}>Xem mẫu: cần biết trước, dễ nhầm, bài tập</a>
        <button class="btn link" disabled={busy} onclick={() => regenerateItem(g.id)}>Soạn lại</button>
      </p>
    </section>
  {/each}

  {#each data.words as w (w.id)}
    {@const j = job(w.id)}
    <section class="card word">
      <div class="word-head">
        <div>
          <span class="ja written">{w.written}</span>
          {#if w.written !== w.reading}<span class="ja muted">【{w.reading}】</span>{/if}
          {#if w.jlpt_level}<span class="badge">N{w.jlpt_level}</span>{/if}
        </div>
        {#if j}
          <span class="job {j.status}">{JOB_LABEL[j.status] ?? j.status}</span>
        {/if}
      </div>
      {#if j?.status === 'failed'}
        <p class="error small">
          {j.error}
          <button class="btn link" disabled={busy} onclick={() => retry(j.id)}>Thử lại</button>
        </p>
      {/if}

      <EditableField
        itemId={w.id}
        field="meanings_vi"
        label="Nghĩa tiếng Việt"
        list
        value={w.meanings_vi?.value ?? []}
        origin={w.meanings_vi?.origin ?? ''}
        placeholder="Chưa có (đang chờ soạn)"
      />
      {#if w.meanings.length}
        <div class="muted small">Tiếng Anh (JMdict): {w.meanings.join('; ')}</div>
      {/if}
      {#if w.kanji.length}
        <EditableField
          itemId={w.id}
          field="han_viet"
          label="Âm Hán Việt"
          value={w.han_viet?.value ?? ''}
          origin={w.han_viet?.origin ?? ''}
        />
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

      <SourceDocs documents={w.documents ?? []} />

      {#if w.examples.length}
        <div class="label muted small">Câu ví dụ <OriginBadge origin="ai" /></div>
        {#each w.examples as ex (ex.id)}
          <div class="example">
            <div class="ja sentence">
              {#each ex.tokens as t, i (i)}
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
      {/if}
      <div class="row">
        <button class="btn link" disabled={busy} onclick={() => regenerateItem(w.id)}>Soạn lại từ này</button>
      </div>
    </section>
  {/each}

  {#if data.kanji.length}
    <h2>Kanji trong bài</h2>
    {#each data.kanji as k (k.id)}
      {@const j = job(k.id)}
      {@const hvMissing = j?.status === 'done' && !k.han_viet.length && !k.han_viet_origin}
      <section class="card kanji">
        <div class="kanji-head">
          <a class="ja literal" href={href('kanji', k.literal)}>{k.literal}</a>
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
                // Nhãn «thiếu âm Hán Việt» đọc từ `k`: cập nhật cùng giá trị vừa lưu.
                k.han_viet = v;
                k.han_viet_origin = 'manual';
              }}
            />
          </div>
          {#if j}
            <span class="job {j.status}" class:missing={hvMissing}>
              {JOB_LABEL[j.status] ?? j.status}{#if hvMissing}, thiếu âm Hán Việt{/if}
            </span>
          {/if}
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
        {#if k.meanings.length}<div class="muted small">Tiếng Anh (KANJIDIC2): {k.meanings.join('; ')}</div>{/if}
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
        {#if j?.status === 'failed'}
          <p class="error small">
            {j.error}
            <button class="btn link" disabled={busy} onclick={() => retry(j.id)}>Thử lại</button>
          </p>
        {/if}
      </section>
    {/each}
  {/if}
{/if}

<style>
  .back {
    margin: 0 0 8px;
  }
  h1 {
    margin: 0 0 8px;
    font-size: 1.3rem;
  }
  .ai {
    border-radius: 10px;
    padding: 8px 10px;
  }
  .ai.off {
    background: #fff4dc;
  }
  .toolbar {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
    margin-bottom: 12px;
  }
  .card + .card {
    margin-top: 10px;
  }
  .word,
  .kanji {
    display: grid;
    gap: 8px;
  }
  .word-head,
  .kanji-head {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 8px;
  }
  .grow {
    flex: 1;
  }
  .written {
    font-size: 1.6rem;
    font-weight: 600;
  }
  .literal {
    font-size: 2.6rem;
    text-decoration: none;
    color: var(--text);
    line-height: 1;
  }
  .job {
    font-size: 0.75rem;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--bg);
    border: 1px solid var(--line);
    color: var(--muted);
    white-space: nowrap;
  }
  .job.failed {
    color: var(--danger);
    border-color: var(--danger);
  }
  .job.done {
    color: var(--theme);
  }
  .job.missing {
    color: var(--danger);
  }
  .label {
    margin-top: 4px;
  }
  .example {
    background: var(--bg);
    border-radius: 10px;
    padding: 8px 10px;
    display: grid;
    gap: 4px;
  }
  .sentence {
    font-size: 1.15rem;
  }
  .linked {
    text-decoration: underline dotted var(--theme);
    text-underline-offset: 4px;
  }
  .unknown {
    text-decoration: underline wavy #d4a017;
    text-underline-offset: 4px;
  }
  .review {
    margin: 0;
    color: #8a5a00;
  }
  .row {
    display: flex;
    justify-content: flex-end;
  }
</style>

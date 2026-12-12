<script>
  /**
   * Sửa tay kế hoạch dạy của Unit (chế độ nâng cao, sếp chốt 12/12/2026): một nút nhỏ trong chi tiết
   * Unit để chỉnh mục tiêu, gỡ câu ví dụ, gỡ quan hệ. Mở ra mới tải (không gọi AI). Máy chủ kiểm bằng
   * cùng luật với bản AI; bản sửa tay dùng ngay và được giữ khi AI soạn lại.
   *
   * Props: seq (số thứ tự Unit của mục tiêu hiện tại).
   */
  import { api } from '../api.js';
  import { objectiveEdit, relationLabel, removeAnchorEdit, removeRelationEdit } from '../unit-plan-edit.js';

  let { seq } = $props();

  let view = $state(null);
  let loading = $state(false);
  let busy = $state(false);
  let error = $state('');
  let saved = $state('');
  let editing = $state(false);
  let draft = $state('');

  const plan = $derived(view?.plan?.plan ?? null);

  async function load() {
    if (view || loading) return;
    loading = true;
    error = '';
    try {
      view = await api.unitPlan(seq);
    } catch (e) {
      error = e.message;
    } finally {
      loading = false;
    }
  }

  async function save(body, done) {
    if (!body || busy) return;
    busy = true;
    error = '';
    saved = '';
    try {
      const out = await api.editUnitPlan(seq, body);
      view = { ...view, plan: out.plan };
      saved = done;
      editing = false;
    } catch (e) {
      error = e.message;
    } finally {
      busy = false;
    }
  }

  function startEdit() {
    draft = plan?.objective ?? '';
    editing = true;
  }
</script>

<details class="plan-edit" ontoggle={(e) => e.currentTarget.open && load()}>
  <summary>Sửa kế hoạch dạy <span class="faint small">(nâng cao)</span></summary>
  <div class="body">
    {#if loading}
      <p class="muted small">Đang tải…</p>
    {:else if view && !plan}
      <p class="muted small">Unit này chưa có kế hoạch dạy. Lingora Coach soạn ở nền khi Unit sắp tới lượt học.</p>
    {:else if plan}
      <p class="faint small">Bản {view.plan.version}{view.plan.origin === 'ai' ? ' do AI soạn' : view.plan.origin === 'manual' ? ' sếp đã sửa' : ' AI soạn, giữ phần sếp sửa'}. Bản sửa tay dùng ngay; AI soạn lại vẫn giữ phần sếp sửa.</p>

      <section>
        <p class="eyebrow">Mục tiêu</p>
        {#if editing}
          <textarea rows="3" bind:value={draft} aria-label="Mục tiêu của Unit"></textarea>
          <div class="row">
            <button class="btn sm primary" type="button" disabled={busy} onclick={() => save(objectiveEdit(draft), 'Đã lưu mục tiêu.')}>Lưu</button>
            <button class="btn sm link" type="button" onclick={() => (editing = false)}>Huỷ</button>
          </div>
          <p class="faint small">Bắt đầu bằng “Sếp có thể”, một câu, 20–160 ký tự.</p>
        {:else}
          <p class="small">{plan.objective ?? 'Chưa có (dùng năng lực đầu ra của Unit).'}</p>
          <button class="btn sm link" type="button" onclick={startEdit}>Sửa mục tiêu</button>
        {/if}
      </section>

      {#if plan.anchors.length}
        <section>
          <p class="eyebrow">Câu ví dụ xuyên suốt</p>
          <ul class="list">
            {#each plan.anchors as a (a.key)}
              <li>
                <span class="ja">{a.ja}</span>
                <span class="muted small">{a.vi}</span>
                <button class="btn sm link" type="button" disabled={busy} onclick={() => save(removeAnchorEdit(plan, a.key), 'Đã gỡ câu ví dụ.')}>Gỡ câu này</button>
              </li>
            {/each}
          </ul>
          <p class="faint small">Gỡ một câu thì điểm giảng và bước luyện dựa trên câu đó cũng bỏ theo.</p>
        </section>
      {/if}

      {#if plan.relations.length}
        <section>
          <p class="eyebrow">Quan hệ dùng để giảng</p>
          <ul class="list">
            {#each plan.relations as r (`${r.from}-${r.to}-${r.kind}`)}
              <li>
                <span class="ja">{relationLabel(r, view.labels)}</span>
                <span class="muted small">{r.note}</span>
                <button class="btn sm link" type="button" disabled={busy} onclick={() => save(removeRelationEdit(r), 'Đã gỡ quan hệ.')}>Gỡ</button>
              </li>
            {/each}
          </ul>
        </section>
      {/if}
    {/if}
    {#if error}<p class="small err" role="alert">{error}</p>{/if}
    {#if saved}<p class="small ok" role="status">{saved}</p>{/if}
  </div>
</details>

<style>
  .plan-edit summary {
    min-height: 44px;
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: var(--fs-sm);
    font-weight: 600;
    color: var(--muted);
    cursor: pointer;
  }
  .body {
    display: grid;
    gap: 12px;
  }
  .body p,
  section {
    margin: 0;
  }
  section {
    display: grid;
    gap: 4px;
  }
  textarea {
    width: 100%;
    font: inherit;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    border: 1px solid var(--line);
    background: var(--surface);
    color: inherit;
  }
  .row {
    display: flex;
    gap: 8px;
  }
  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 8px;
  }
  .list li {
    display: grid;
    gap: 2px;
    justify-items: start;
    padding: 8px 10px;
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }
  .err {
    color: var(--danger, #b42318);
  }
  .ok {
    color: var(--theme-ink);
  }
</style>

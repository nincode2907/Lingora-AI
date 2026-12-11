<script>
  /**
   * Soạn hàng loạt cho danh sách Ngữ pháp, đặt ở màn quản lý AI (không ở màn học): dịch nhanh nghĩa
   * ngắn (`grammar_gloss`) và gắn nhóm chức năng (`grammar_group`). Bấm chỉ xếp việc nền; khi còn
   * việc đang chạy thì hỏi tiến độ nhẹ tay (4 giây một lần, nghỉ khi tab ẩn).
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import { countsFor, translateButton, progressLine, groupingLine } from '../grammar-view.js';

  let translation = $state(null);
  let grouping = $state(null);
  let aiEnabled = $state(false);
  let busy = $state('');
  let error = $state('');

  const counts = $derived(countsFor(translation, 0));
  const button = $derived(translateButton(0, counts, busy === 'translate', aiEnabled));
  const progress = $derived(progressLine(counts, aiEnabled, brand.features.coach));
  const group = $derived(groupingLine(grouping, aiEnabled, brand.features.coach));
  const polling = $derived(counts.in_flight > 0 || (grouping?.in_flight ?? 0) > 0);

  async function refresh() {
    try {
      const [t, g] = await Promise.all([api.grammarTranslation(), api.grammarGrouping()]);
      translation = t;
      grouping = g;
      aiEnabled = !!(t.ai_enabled ?? g.ai_enabled);
    } catch (e) {
      error = e.message;
    }
  }

  async function translate() {
    busy = 'translate';
    error = '';
    try {
      const r = await api.translateGrammar(null);
      translation = r.translation;
    } catch (e) {
      error = e.message;
    } finally {
      busy = '';
    }
  }

  async function tag() {
    busy = 'group';
    error = '';
    try {
      const r = await api.tagGrammarGroups();
      grouping = r.grouping;
    } catch (e) {
      error = e.message;
    } finally {
      busy = '';
    }
  }

  $effect(() => {
    if (!polling) return;
    const timer = setInterval(() => {
      if (!document.hidden) refresh();
    }, 4000);
    return () => clearInterval(timer);
  });

  onMount(refresh);
</script>

<section class="panel batch" aria-labelledby="c-grammar-batch">
  <h3 id="c-grammar-batch">Soạn hàng loạt cho Ngữ pháp</h3>
  <p class="muted small lead">
    Việc chạy nền theo lô; bản sếp sửa tay không bị ghi đè. Bài giảng từng mẫu vẫn chỉ soạn khi sếp mở học mẫu đó.
  </p>
  {#if error}<p class="error small">{error}</p>{/if}
  <div class="row-item">
    <div class="txt">
      <span class="what">Dịch nghĩa ngắn sang tiếng Việt</span>
      <span class="muted small" aria-live="polite">
        {#if !translation}Đang tải…{:else}{progress.done}{#if progress.text}{' · '}{progress.text}{/if}{/if}
      </span>
    </div>
    {#if translation && !button.hidden}
      <button class="btn soft sm" type="button" disabled={button.disabled} onclick={translate}>{button.label}</button>
    {/if}
  </div>
  <div class="row-item">
    <div class="txt">
      <span class="what">Gắn nhóm chức năng</span>
      <span class="muted small" aria-live="polite">{grouping ? group.text : 'Đang tải…'}</span>
    </div>
    {#if group.canTag}
      <button class="btn soft sm" type="button" disabled={busy === 'group'} onclick={tag}>
        Gắn nhóm cho {grouping.pending} mẫu
      </button>
    {/if}
  </div>
</section>

<style>
  .batch {
    display: grid;
    gap: 10px;
  }
  .batch h3 {
    margin: 0;
  }
  .lead {
    margin: 0;
  }
  .row-item {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px 12px;
    padding-top: 10px;
    border-top: 1px solid var(--line);
  }
  .txt {
    display: grid;
    gap: 2px;
    min-width: 0;
  }
  .what {
    font-weight: 600;
  }
</style>

<script>
  /**
   * Thông báo «phát hiện tiến bộ» của Lingora Coach (Knowledge Radar) trên màn Hôm nay. Chỉ hiện khi
   * máy chủ thấy đủ căn cứ (`radar.notice`); lời do code soạn, không đoán sếp học ở đâu. Đóng thì máy
   * chủ ghi lại để không nhắc lại cùng tín hiệu.
   */
  import { onMount } from 'svelte';
  import brand from '../../../assets/brand/brand.json';
  import { api } from '../api.js';
  import CoachOrb from './CoachOrb.svelte';
  import { etaChange } from '../radar-view.js';

  let notice = $state(null);
  let busy = $state(false);

  onMount(async () => {
    try {
      notice = (await api.radar())?.notice ?? null;
    } catch {
      notice = null;
    }
  });

  const eta = $derived(etaChange(notice));

  async function dismiss() {
    busy = true;
    try {
      await api.dismissRadarNotice();
      notice = null;
    } finally {
      busy = false;
    }
  }
</script>

{#if notice}
  <section class="card radar" aria-labelledby="radar-h">
    <div class="top">
      <CoachOrb state="new" size={36} />
      <span class="who">{brand.features.coach} · Knowledge Radar</span>
    </div>
    <h2 id="radar-h">{notice.title}</h2>
    {#if notice.confirmed.length}
      <div class="nums">
        <div><strong>+{notice.confirmed.length}</strong><span>mục được xác nhận thêm</span></div>
        {#if eta}<div><strong>{eta.days} ngày</strong><span>rút ngắn dự kiến</span></div>{/if}
      </div>
    {/if}
    <p>{notice.text}</p>
    <p class="ask">{notice.ask}</p>
    <div class="row">
      <a class="btn soft sm" href="#/roadmap">Xem bằng chứng</a>
      <button class="btn sm sec" type="button" disabled={busy} onclick={dismiss}>Đã xem</button>
    </div>
  </section>
{/if}

<style>
  .radar {
    display: grid;
    gap: 10px;
    border: 1px solid color-mix(in srgb, var(--accent, #0f7a5a) 30%, transparent);
  }
  .top {
    display: flex;
    align-items: center;
    gap: 10px;
  }
  .who {
    font-size: 0.85rem;
    font-weight: 600;
    color: var(--muted);
  }
  h2 {
    margin: 0;
    font-size: 1.2rem;
  }
  p {
    margin: 0;
  }
  .nums {
    display: flex;
    gap: 24px;
  }
  .nums div {
    display: grid;
  }
  .nums strong {
    font-size: 1.6rem;
    line-height: 1.1;
  }
  .nums span {
    font-size: 0.85rem;
    color: var(--muted);
  }
  .ask {
    color: var(--muted);
  }
  .row {
    display: flex;
    gap: 8px;
    flex-wrap: wrap;
  }
</style>

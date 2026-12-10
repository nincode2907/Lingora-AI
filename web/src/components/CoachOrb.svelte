<script>
  /**
   * Quả cầu của Lingora Coach: khối cầu mềm trong dải xanh của logo (#058261 → #1FDF96) với ngôi sao lấp lánh.
   * Không mặt, không linh vật. Chuyển động chỉ theo trạng thái thật:
   *   analyzing   ánh bóng xoay chậm + vòng sóng lan ra. Chỉ dùng khi có việc Coach đang chạy (xem coach-state.js).
   *   new         chấm nhỏ ở góc, một lần sáng nhẹ rồi đứng yên.
   *   ready       thở rất nhẹ.
   *   offline     mất màu, đứng yên.
   *   needs_data, idle   đứng yên.
   * Máy bật «giảm chuyển động» thì mọi chuyển động tắt (trạng thái vẫn đọc được qua nhãn, chấm và màu).
   */
  import brand from '../../../assets/brand/brand.json';

  /** state: 'ready' | 'analyzing' | 'new' | 'offline' | 'needs_data' | 'idle'; size: px. */
  let { state = 'idle', size = 40, label = '', decorative = false } = $props();

  const LABELS = {
    ready: 'sẵn sàng',
    analyzing: 'đang phân tích',
    new: 'có điều mới cho sếp',
    offline: 'chưa kết nối',
    needs_data: 'cần thêm dữ liệu',
    idle: '',
  };

  const name = brand.features.coach;
  const known = $derived(state in LABELS ? state : 'idle');
  const text = $derived(label || (LABELS[known] ? `${name}, ${LABELS[known]}` : name));
</script>

<span
  class="orb {known}"
  style="--s: {size}px"
  role={decorative ? undefined : 'img'}
  aria-label={decorative ? undefined : text}
  aria-hidden={decorative ? 'true' : undefined}
>
  {#if known === 'analyzing'}<i class="ring" aria-hidden="true"></i><i class="ring r2" aria-hidden="true"></i>{/if}
  <span class="ball" aria-hidden="true">
    <i class="sheen"></i>
    <svg class="spark" viewBox="0 0 24 24" aria-hidden="true">
      <path d="M12 2.2c.5 4.9 2.3 8.1 5.4 9.8-3.1 1.7-4.9 4.9-5.4 9.8-.5-4.9-2.3-8.1-5.4-9.8C9.7 10.3 11.5 7.1 12 2.2z" fill="currentColor" />
      <path class="mini" d="M19.2 2.8c.2 1.6.8 2.6 1.9 3.2-1.1.6-1.7 1.6-1.9 3.2-.2-1.6-.8-2.6-1.9-3.2 1.1-.6 1.7-1.6 1.9-3.2z" fill="currentColor" />
    </svg>
  </span>
  {#if known === 'new'}<i class="badge-dot" aria-hidden="true"></i>{/if}
</span>

<style>
  .orb {
    position: relative;
    flex: none;
    display: inline-grid;
    place-items: center;
    width: var(--s);
    height: var(--s);
    vertical-align: middle;
  }
  .ball {
    position: relative;
    display: grid;
    place-items: center;
    width: 100%;
    height: 100%;
    border-radius: 50%;
    overflow: hidden;
    color: #fff;
    /* Khối cầu: điểm sáng lệch trên trái, tối dần về dưới phải. */
    background:
      radial-gradient(circle at 32% 26%, rgba(255, 255, 255, 0.55) 0, rgba(255, 255, 255, 0) 38%),
      radial-gradient(circle at 70% 80%, rgba(4, 80, 58, 0.55) 0, rgba(4, 80, 58, 0) 60%),
      linear-gradient(145deg, #1fdf96 0%, #0aa877 46%, #058261 100%);
    box-shadow:
      0 1px 2px rgba(5, 70, 52, 0.25),
      0 calc(var(--s) * 0.16) calc(var(--s) * 0.34) calc(var(--s) * -0.12) rgba(5, 130, 97, 0.55),
      inset 0 calc(var(--s) * -0.06) calc(var(--s) * 0.12) rgba(3, 60, 44, 0.22),
      inset 0 calc(var(--s) * 0.03) calc(var(--s) * 0.05) rgba(255, 255, 255, 0.35);
  }
  /* Ánh bóng: dải sáng mờ, đứng yên; chỉ xoay khi analyzing. */
  .sheen {
    position: absolute;
    inset: -20%;
    border-radius: 50%;
    background: conic-gradient(from 0deg, rgba(255, 255, 255, 0) 0deg, rgba(255, 255, 255, 0.34) 55deg, rgba(255, 255, 255, 0) 120deg, rgba(255, 255, 255, 0) 360deg);
    opacity: 0.55;
    pointer-events: none;
  }
  .spark {
    position: relative;
    width: 52%;
    height: 52%;
    filter: drop-shadow(0 1px 2px rgba(3, 60, 44, 0.35));
  }
  .spark .mini {
    opacity: 0.85;
  }
  .spark {
    overflow: visible;
  }

  /* Hai vòng sóng khi đang phân tích. */
  .ring {
    position: absolute;
    inset: 0;
    border-radius: 50%;
    border: max(1.5px, calc(var(--s) * 0.035)) solid #1fdf96;
    opacity: 0;
    pointer-events: none;
  }

  /* Chấm «có điều mới». */
  .badge-dot {
    position: absolute;
    top: calc(var(--s) * 0.02);
    right: calc(var(--s) * 0.02);
    width: max(9px, calc(var(--s) * 0.24));
    height: max(9px, calc(var(--s) * 0.24));
    border-radius: 50%;
    background: #f2a516;
    border: max(2px, calc(var(--s) * 0.05)) solid var(--card, #fff);
    box-sizing: content-box;
    transform: translate(35%, -35%);
  }

  /* ---- Chuyển động theo trạng thái ---- */
  .analyzing .sheen {
    opacity: 0.9;
    animation: orb-spin 3.6s linear infinite;
  }
  .analyzing .ring {
    animation: orb-ring 2.4s ease-out infinite;
  }
  .analyzing .ring.r2 {
    animation-delay: 1.2s;
  }
  .ready .ball {
    animation: orb-breathe 5.5s ease-in-out infinite;
  }
  .new .badge-dot {
    animation: orb-glow 2.4s ease-out 0.3s 1 both;
  }

  /* Mất kết nối: xám lục, không sáng. */
  .offline .ball {
    filter: saturate(0.12) brightness(1.04);
    opacity: 0.8;
  }
  .offline .sheen {
    opacity: 0.25;
  }
  .needs_data .ball {
    filter: saturate(0.85);
  }

  @keyframes orb-spin {
    to {
      transform: rotate(360deg);
    }
  }
  @keyframes orb-ring {
    0% {
      transform: scale(1);
      opacity: 0.55;
    }
    100% {
      transform: scale(1.55);
      opacity: 0;
    }
  }
  @keyframes orb-breathe {
    0%,
    100% {
      transform: scale(1);
    }
    50% {
      transform: scale(1.035);
    }
  }
  @keyframes orb-glow {
    0% {
      box-shadow: 0 0 0 0 rgba(242, 165, 22, 0.55);
    }
    70% {
      box-shadow: 0 0 0 calc(var(--s) * 0.22) rgba(242, 165, 22, 0);
    }
    100% {
      box-shadow: 0 0 0 0 rgba(242, 165, 22, 0);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .analyzing .sheen,
    .analyzing .ring,
    .ready .ball,
    .new .badge-dot {
      animation: none;
    }
    /* Không có sóng thì vòng ngoài hiện mờ cố định để vẫn thấy «đang làm việc». */
    .analyzing .ring.r2 {
      display: none;
    }
    .analyzing .ring {
      opacity: 0.35;
      transform: scale(1.2);
    }
  }
</style>

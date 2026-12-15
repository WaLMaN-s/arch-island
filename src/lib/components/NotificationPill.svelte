<script lang="ts">
  import type { NotificationPayload } from '$lib/types';
  import { islandState } from '$lib/stores/islandState.svelte';
  import {
    Bell,
    Calendar,
    ExternalLink,
    Globe,
    Maximize2,
    MessageCircle,
    Music,
    X,
  } from 'lucide-svelte';

  let { notification }: { notification: NotificationPayload } = $props();

  type ThemeKind = 'whatsapp' | 'browser' | 'music' | 'schedule' | 'default';

  let combinedText = $derived(
    `${notification.app_name || ''} ${notification.desktop_entry || ''} ${notification.summary || ''} ${notification.body || ''} ${notification.icon || ''}`.toLowerCase()
  );

  let theme = $derived.by((): ThemeKind => {
    if (combinedText.includes('whatsapp') || combinedText.includes('wa.me')) {
      return 'whatsapp';
    }
    if (
      combinedText.includes('jadwal kuliah') ||
      combinedText.includes('mata kuliah') ||
      notification.icon === 'appointment-soon'
    ) {
      return 'schedule';
    }
    if (combinedText.includes('spotify') || combinedText.includes('now playing')) {
      return 'music';
    }
    if (
      combinedText.includes('firefox') ||
      combinedText.includes('chromium') ||
      combinedText.includes('chrome') ||
      combinedText.includes('brave') ||
      combinedText.includes('zen')
    ) {
      return 'browser';
    }
    return 'default';
  });

  let displayAppLabel = $derived.by(() => {
    if (theme === 'whatsapp') return 'WhatsApp';
    if (theme === 'schedule') return 'Kuliah';
    const raw = (notification.app_name || '').trim();
    if (!raw || raw.toLowerCase() === 'notify-send') return 'Notifikasi';
    return raw;
  });

  let isJumpable = $derived(islandState.isExternalAppNotification(notification));

  function openNotif(e: MouseEvent) {
    e.stopPropagation();
    islandState.openNotification(notification);
  }

  function openDetail(e: MouseEvent) {
    e.stopPropagation();
    islandState.openNotificationDetail(notification);
  }

  function dismiss(e: MouseEvent) {
    e.stopPropagation();
    islandState.dismissNotification();
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
  class="notification-card theme-{theme}"
  class:paused={islandState.isHovered}
  onclick={openNotif}
  title={isJumpable ? `Klik untuk langsung buka tab/aplikasi ${displayAppLabel}` : 'Klik untuk membuka notifikasi'}
>
  <div class="notif-icon-badge">
    {#if theme === 'whatsapp'}
      <MessageCircle size={17} strokeWidth={2.2} />
    {:else if theme === 'browser'}
      <Globe size={17} strokeWidth={2.1} />
    {:else if theme === 'music'}
      <Music size={17} strokeWidth={2.1} />
    {:else if theme === 'schedule'}
      <Calendar size={17} strokeWidth={2.1} />
    {:else}
      <Bell size={17} strokeWidth={2.1} />
    {/if}
  </div>

  <div class="notif-content">
    <div class="notif-header">
      <span class="summary">{notification.summary || displayAppLabel}</span>
      <span class="app-tag">{displayAppLabel}</span>
      {#if isJumpable}
        <span class="jump-cue" aria-hidden="true">
          <ExternalLink size={10} />
        </span>
      {/if}
    </div>
    {#if notification.body}
      <p class="body-text">{notification.body}</p>
    {:else}
      <p class="body-text muted">{isJumpable ? 'Klik untuk langsung membuka tab' : 'Notifikasi baru masuk'}</p>
    {/if}
  </div>

  <div class="pill-actions">
    <button
      type="button"
      class="icon-btn detail-btn"
      onclick={openDetail}
      title="Lihat detail di Island"
    >
      <Maximize2 size={12} />
    </button>
    <button
      type="button"
      class="icon-btn dismiss-btn"
      onclick={dismiss}
      title="Tutup"
    >
      <X size={13} />
    </button>
  </div>

  <!-- Subtle bottom countdown bar (pauses while hovered) -->
  {#key notification.id}
    <div class="progress-track">
      <div class="progress-bar"></div>
    </div>
  {/key}
</div>

<style>
  .notification-card {
    --accent: #38bdf8;
    --accent-soft: rgba(56, 189, 248, 0.16);
    --accent-border: rgba(56, 189, 248, 0.34);

    position: relative;
    display: flex;
    align-items: center;
    width: 100%;
    height: 100%;
    gap: 11px;
    padding: 10px 14px 12px 13px;
    box-sizing: border-box;
    cursor: pointer;
    overflow: hidden;
    border-radius: 0 0 21px 21px;
    background: linear-gradient(
      180deg,
      rgba(255, 255, 255, 0.04) 0%,
      rgba(15, 18, 28, 0.15) 100%
    );
    transition: background 0.18s ease;
    animation: notifPopIn 0.28s cubic-bezier(0.22, 1, 0.36, 1);
  }

  .notification-card:hover {
    background: linear-gradient(
      180deg,
      rgba(255, 255, 255, 0.075) 0%,
      rgba(255, 255, 255, 0.02) 100%
    );
  }

  .notification-card.theme-whatsapp {
    --accent: #25d366;
    --accent-soft: rgba(37, 211, 102, 0.17);
    --accent-border: rgba(37, 211, 102, 0.38);
  }

  .notification-card.theme-browser {
    --accent: #fb923c;
    --accent-soft: rgba(251, 146, 60, 0.16);
    --accent-border: rgba(251, 146, 60, 0.36);
  }

  .notification-card.theme-music {
    --accent: #1db954;
    --accent-soft: rgba(29, 185, 84, 0.16);
    --accent-border: rgba(29, 185, 84, 0.36);
  }

  .notification-card.theme-schedule {
    --accent: #818cf8;
    --accent-soft: rgba(129, 140, 248, 0.18);
    --accent-border: rgba(129, 140, 248, 0.38);
  }

  .notif-icon-badge {
    width: 36px;
    height: 36px;
    border-radius: 12px;
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    color: var(--accent);
    display: flex;
    align-items: center;
    justify-content: center;
    flex-shrink: 0;
    box-shadow: 0 4px 14px -2px var(--accent-soft);
  }

  .notif-content {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: 2px;
  }

  .notif-header {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .summary {
    font-size: 12.5px;
    font-weight: 700;
    color: #f8fafc;
    letter-spacing: -0.01em;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .app-tag {
    font-size: 9px;
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--accent);
    background: var(--accent-soft);
    border: 1px solid var(--accent-border);
    padding: 1px 5px;
    border-radius: 5px;
    flex-shrink: 0;
    line-height: 1.35;
  }

  .jump-cue {
    display: inline-flex;
    align-items: center;
    color: rgba(255, 255, 255, 0.45);
    flex-shrink: 0;
    transition: color 0.15s ease, transform 0.15s ease;
  }

  .notification-card:hover .jump-cue {
    color: var(--accent);
    transform: translate(1px, -1px);
  }

  .body-text {
    font-size: 11px;
    font-weight: 450;
    color: #cbd5e1;
    margin: 0;
    line-height: 1.3;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .body-text.muted {
    color: rgba(203, 213, 225, 0.55);
    font-style: italic;
  }

  .pill-actions {
    display: flex;
    align-items: center;
    gap: 5px;
    flex-shrink: 0;
  }

  .icon-btn {
    width: 24px;
    height: 24px;
    border-radius: 8px;
    background: rgba(255, 255, 255, 0.06);
    border: 1px solid rgba(255, 255, 255, 0.1);
    color: rgba(226, 232, 240, 0.72);
    cursor: pointer;
    padding: 0;
    display: flex;
    align-items: center;
    justify-content: center;
    transition: all 0.15s ease;
  }

  .detail-btn:hover {
    background: var(--accent-soft);
    border-color: var(--accent-border);
    color: var(--accent);
  }

  .dismiss-btn:hover {
    background: rgba(239, 68, 68, 0.24);
    border-color: rgba(239, 68, 68, 0.45);
    color: #fca5a5;
  }

  .progress-track {
    position: absolute;
    left: 16px;
    right: 16px;
    bottom: 2px;
    height: 2px;
    background: rgba(255, 255, 255, 0.06);
    border-radius: 99px;
    overflow: hidden;
    pointer-events: none;
  }

  .progress-bar {
    height: 100%;
    width: 100%;
    background: linear-gradient(90deg, var(--accent), rgba(255, 255, 255, 0.65));
    border-radius: 99px;
    transform-origin: left center;
    animation: notifCountdown 6s linear forwards;
  }

  .notification-card.paused .progress-bar {
    animation-play-state: paused;
  }

  @keyframes notifCountdown {
    from {
      transform: scaleX(1);
    }
    to {
      transform: scaleX(0);
    }
  }

  @keyframes notifPopIn {
    0% {
      opacity: 0;
      transform: translateY(-6px) scale(0.97);
    }
    100% {
      opacity: 1;
      transform: translateY(0) scale(1);
    }
  }
</style>
